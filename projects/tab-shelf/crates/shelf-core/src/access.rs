//! Cloudflare Access token checks.
//!
//! Access puts a signed JWT in the `Cf-Access-Jwt-Assertion` header of every
//! request it lets through. The Worker checks it again anyway, so a
//! misconfigured Access policy fails closed instead of open.
//! Docs: <https://developers.cloudflare.com/cloudflare-one/access-controls/applications/http-apps/authorization-cookie/validating-json/>
//!
//! Signatures are RS256 (RSASSA-PKCS1-v1_5 with SHA-256, RFC 7518 §3.3),
//! checked with the pure-Rust `rsa` crate. Only public-key operations happen
//! here, so the crate's private-key timing advisory (RUSTSEC-2023-0071) does
//! not apply.

use base64::{Engine, engine::general_purpose::URL_SAFE_NO_PAD};
use rsa::pkcs1v15::{Signature, VerifyingKey};
use rsa::sha2::Sha256;
use rsa::signature::Verifier;
use rsa::{BoxedUint, PublicKey};
use serde::Deserialize;

use crate::ShelfError;

/// Clock skew tolerated on `exp` and `nbf`, in seconds.
const LEEWAY_SECS: i64 = 30;

/// Where tokens must come from and who the owner is. All three values are
/// Worker secrets, so nothing account-specific lives in the repo.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AccessConfig {
    /// The Access team domain, e.g. `https://myteam.cloudflareaccess.com`.
    pub team_domain: String,
    /// The Access application's AUD tag.
    pub audience: String,
    /// The one email address allowed to use the shelf in a browser.
    pub owner_email: String,
}

impl AccessConfig {
    /// The expected `iss` claim: the team domain without a trailing slash.
    pub fn issuer(&self) -> &str {
        self.team_domain.trim_end_matches('/')
    }

    /// Where Access publishes the keys that sign its tokens.
    pub fn certs_url(&self) -> String {
        format!("{}/cdn-cgi/access/certs", self.issuer())
    }
}

/// Who a verified request comes from.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Caller {
    /// The owner, logged in through the identity provider.
    Owner,
    /// A service token; `client_id` is its `CF-Access-Client-Id`.
    Service { client_id: String },
}

/// The key set served at [`AccessConfig::certs_url`].
#[derive(Debug, Clone, Deserialize)]
pub struct Jwks {
    pub keys: Vec<Jwk>,
}

/// One public key from the key set. Non-RSA keys parse but never match.
#[derive(Debug, Clone, Deserialize)]
pub struct Jwk {
    pub kid: String,
    pub kty: String,
    #[serde(default)]
    pub n: String,
    #[serde(default)]
    pub e: String,
}

impl Jwks {
    fn find(&self, kid: &str) -> Option<&Jwk> {
        self.keys.iter().find(|k| k.kid == kid && k.kty == "RSA")
    }
}

#[derive(Debug, Deserialize)]
struct Header {
    alg: String,
    kid: Option<String>,
}

#[derive(Debug, Deserialize)]
#[serde(untagged)]
enum Audience {
    One(String),
    Many(Vec<String>),
}

impl Audience {
    fn contains(&self, wanted: &str) -> bool {
        match self {
            Audience::One(aud) => aud == wanted,
            Audience::Many(auds) => auds.iter().any(|a| a == wanted),
        }
    }
}

/// The claims this check reads. Access sends more; they are ignored.
#[derive(Debug, Deserialize)]
struct Claims {
    aud: Audience,
    iss: String,
    exp: i64,
    nbf: Option<i64>,
    /// The user's id; empty for service tokens.
    #[serde(default)]
    sub: String,
    email: Option<String>,
    /// The service token's Client ID.
    common_name: Option<String>,
}

/// Verifies an Access token and says who sent it.
///
/// Returns [`ShelfError::UnknownSigningKey`] when the token's `kid` is not in
/// `jwks`: Access rotates keys, so refresh the key set once and retry.
pub fn verify(
    token: &str,
    jwks: &Jwks,
    cfg: &AccessConfig,
    now_secs: i64,
) -> Result<Caller, ShelfError> {
    let (signing_input, header_b64, payload_b64, sig_b64) = split(token)?;
    let header: Header = decode_json(header_b64)?;
    if header.alg != "RS256" {
        return Err(ShelfError::TokenRejected(
            "signature algorithm is not RS256",
        ));
    }
    let kid = header
        .kid
        .ok_or(ShelfError::MalformedToken("header has no kid"))?;
    let jwk = jwks.find(&kid).ok_or(ShelfError::UnknownSigningKey)?;
    let signature = decode_b64(sig_b64)?;
    check_signature(jwk, signing_input.as_bytes(), &signature)?;
    let claims: Claims = decode_json(payload_b64)?;
    check_claims(&claims, cfg, now_secs)
}

/// Splits `header.payload.signature`; also returns `header.payload`, the bytes
/// the signature covers.
fn split(token: &str) -> Result<(&str, &str, &str, &str), ShelfError> {
    let (signing_input, sig) = token.rsplit_once('.').ok_or(ShelfError::MalformedToken(
        "expected three dot-separated parts",
    ))?;
    let (header, payload) = signing_input
        .split_once('.')
        .ok_or(ShelfError::MalformedToken(
            "expected three dot-separated parts",
        ))?;
    if payload.contains('.') {
        return Err(ShelfError::MalformedToken(
            "expected three dot-separated parts",
        ));
    }
    Ok((signing_input, header, payload, sig))
}

fn decode_b64(part: &str) -> Result<Vec<u8>, ShelfError> {
    URL_SAFE_NO_PAD
        .decode(part)
        .map_err(|_| ShelfError::MalformedToken("part is not base64url"))
}

fn decode_json<T: for<'de> Deserialize<'de>>(part: &str) -> Result<T, ShelfError> {
    serde_json::from_slice(&decode_b64(part)?)
        .map_err(|_| ShelfError::MalformedToken("part is not the expected JSON"))
}

fn check_signature(jwk: &Jwk, message: &[u8], signature: &[u8]) -> Result<(), ShelfError> {
    let n = decode_b64(&jwk.n)?;
    let e = decode_b64(&jwk.e)?;
    let key = PublicKey::new(
        BoxedUint::from_be_slice_vartime(&n),
        BoxedUint::from_be_slice_vartime(&e),
    )
    .map_err(|_| ShelfError::TokenRejected("signing key is not a usable RSA key"))?;
    let signature = Signature::try_from(signature)
        .map_err(|_| ShelfError::TokenRejected("signature has the wrong length"))?;
    VerifyingKey::<Sha256>::new(key)
        .verify(message, &signature)
        .map_err(|_| ShelfError::TokenRejected("bad signature"))
}

fn check_claims(claims: &Claims, cfg: &AccessConfig, now: i64) -> Result<Caller, ShelfError> {
    if claims.iss != cfg.issuer() {
        return Err(ShelfError::TokenRejected("wrong issuer"));
    }
    if !claims.aud.contains(&cfg.audience) {
        return Err(ShelfError::TokenRejected("wrong audience"));
    }
    if now >= claims.exp + LEEWAY_SECS {
        return Err(ShelfError::TokenRejected("expired"));
    }
    if claims.nbf.is_some_and(|nbf| now + LEEWAY_SECS < nbf) {
        return Err(ShelfError::TokenRejected("not valid yet"));
    }
    identify(claims, cfg)
}

/// A user token has a `sub`; a service token has an empty `sub` and its
/// Client ID in `common_name`.
fn identify(claims: &Claims, cfg: &AccessConfig) -> Result<Caller, ShelfError> {
    if !claims.sub.is_empty() {
        let is_owner = claims
            .email
            .as_deref()
            .is_some_and(|email| email.eq_ignore_ascii_case(&cfg.owner_email));
        return if is_owner {
            Ok(Caller::Owner)
        } else {
            Err(ShelfError::TokenRejected("not the owner"))
        };
    }
    match claims.common_name.as_deref() {
        Some(client_id) if !client_id.is_empty() => Ok(Caller::Service {
            client_id: client_id.to_owned(),
        }),
        _ => Err(ShelfError::TokenRejected("token names no user or service")),
    }
}

#[cfg(test)]
mod tests {
    use std::sync::OnceLock;

    use rsa::PrivateKey;
    use rsa::pkcs1v15::SigningKey;
    use rsa::signature::{SignatureEncoding, Signer};
    use rsa::traits::PublicKeyParts;
    use serde_json::{Value, json};

    use super::*;

    const NOW: i64 = 1_797_448_268;
    const KID: &str = "test-key-1";

    fn cfg() -> AccessConfig {
        AccessConfig {
            team_domain: "https://example-team.cloudflareaccess.com".into(),
            audience: "aud-tag-123".into(),
            owner_email: "Owner@Example.org".into(),
        }
    }

    /// One 2048-bit key for the whole test binary; generation is slow.
    fn key() -> &'static PrivateKey {
        static KEY: OnceLock<PrivateKey> = OnceLock::new();
        KEY.get_or_init(|| PrivateKey::new(&mut rand::rng(), 2048).expect("keygen"))
    }

    fn jwks() -> Jwks {
        let public = PublicKey::from(key());
        Jwks {
            keys: vec![Jwk {
                kid: KID.into(),
                kty: "RSA".into(),
                n: URL_SAFE_NO_PAD.encode(public.n().to_be_bytes_trimmed_vartime()),
                e: URL_SAFE_NO_PAD.encode(public.e().to_be_bytes_trimmed_vartime()),
            }],
        }
    }

    fn sign(header: &Value, claims: &Value) -> String {
        let input = format!(
            "{}.{}",
            URL_SAFE_NO_PAD.encode(header.to_string()),
            URL_SAFE_NO_PAD.encode(claims.to_string())
        );
        let sig = SigningKey::<Sha256>::new(key().clone()).sign(input.as_bytes());
        format!("{input}.{}", URL_SAFE_NO_PAD.encode(sig.to_bytes()))
    }

    fn header() -> Value {
        json!({ "alg": "RS256", "kid": KID, "typ": "JWT" })
    }

    fn owner_claims() -> Value {
        json!({
            "aud": ["aud-tag-123"],
            "iss": "https://example-team.cloudflareaccess.com",
            "exp": NOW + 3600, "iat": NOW, "nbf": NOW,
            "sub": "7335d417-61da-459d-899c-0a01c76a2f94",
            "email": "owner@example.org",
            "type": "app",
        })
    }

    fn service_claims() -> Value {
        json!({
            "aud": "aud-tag-123",
            "iss": "https://example-team.cloudflareaccess.com",
            "exp": NOW + 3600, "iat": NOW,
            "sub": "",
            "common_name": "client-id-abc.access",
            "type": "app",
        })
    }

    fn with(mut claims: Value, key: &str, value: Value) -> Value {
        claims[key] = value;
        claims
    }

    fn check(token: &str) -> Result<Caller, ShelfError> {
        verify(token, &jwks(), &cfg(), NOW)
    }

    #[test]
    fn accepts_the_owner() {
        assert_eq!(check(&sign(&header(), &owner_claims())), Ok(Caller::Owner));
    }

    #[test]
    fn accepts_a_service_token() {
        assert_eq!(
            check(&sign(&header(), &service_claims())),
            Ok(Caller::Service {
                client_id: "client-id-abc.access".into()
            })
        );
    }

    #[test]
    fn refuses_someone_else() {
        let claims = with(owner_claims(), "email", json!("intruder@example.org"));
        assert_eq!(
            check(&sign(&header(), &claims)),
            Err(ShelfError::TokenRejected("not the owner"))
        );
    }

    #[test]
    fn refuses_wrong_issuer_audience_and_time() {
        let cases = [
            (
                with(
                    owner_claims(),
                    "iss",
                    json!("https://evil.cloudflareaccess.com"),
                ),
                "wrong issuer",
            ),
            (
                with(owner_claims(), "aud", json!(["other-app"])),
                "wrong audience",
            ),
            (with(owner_claims(), "exp", json!(NOW - 60)), "expired"),
            (
                with(owner_claims(), "nbf", json!(NOW + 600)),
                "not valid yet",
            ),
        ];
        for (claims, why) in cases {
            assert_eq!(
                check(&sign(&header(), &claims)),
                Err(ShelfError::TokenRejected(why))
            );
        }
    }

    #[test]
    fn refuses_a_token_with_no_identity() {
        let claims = with(service_claims(), "common_name", json!(""));
        assert_eq!(
            check(&sign(&header(), &claims)),
            Err(ShelfError::TokenRejected("token names no user or service"))
        );
    }

    #[test]
    fn refuses_a_tampered_payload() {
        let token = sign(&header(), &owner_claims());
        let mut parts: Vec<String> = token.split('.').map(str::to_owned).collect();
        let forged = with(owner_claims(), "email", json!("intruder@example.org"));
        parts[1] = URL_SAFE_NO_PAD.encode(forged.to_string());
        assert_eq!(
            check(&parts.join(".")),
            Err(ShelfError::TokenRejected("bad signature"))
        );
    }

    #[test]
    fn refuses_other_algorithms() {
        for alg in ["none", "HS256", "RS512"] {
            let header = json!({ "alg": alg, "kid": KID });
            assert_eq!(
                check(&sign(&header, &owner_claims())),
                Err(ShelfError::TokenRejected(
                    "signature algorithm is not RS256"
                ))
            );
        }
    }

    #[test]
    fn reports_an_unknown_key_for_refresh() {
        let header = json!({ "alg": "RS256", "kid": "rotated-key" });
        assert_eq!(
            check(&sign(&header, &owner_claims())),
            Err(ShelfError::UnknownSigningKey)
        );
    }

    #[test]
    fn refuses_malformed_tokens() {
        for token in ["", "a.b", "a.b.c.d", "!!.@@.##"] {
            assert!(
                matches!(check(token), Err(ShelfError::MalformedToken(_))),
                "{token:?} should be malformed"
            );
        }
    }
}
