//! Who is calling: the Access JWT check and the CSRF origin check.

use std::cell::RefCell;
use std::fmt;

use shelf_core::ShelfError;
use shelf_core::access::{self, AccessConfig, Caller, Jwks};
use worker::{Date, Env, Fetch, Request, Url};

/// Access re-signs with new keys now and then; refetch at least this often.
const JWKS_MAX_AGE_MS: u64 = 60 * 60 * 1000;

thread_local! {
    /// Key set cached per isolate, with the time it was fetched.
    static JWKS: RefCell<Option<(Jwks, u64)>> = const { RefCell::new(None) };
}

/// Why a request was turned away. Logged, never shown to the caller.
#[derive(Debug)]
pub enum Denied {
    /// The three Access settings aren't all present, so nothing is allowed.
    NotConfigured,
    NoToken,
    Token(ShelfError),
    KeyFetch(String),
}

impl fmt::Display for Denied {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Denied::NotConfigured => write!(f, "Access settings missing; refusing everything"),
            Denied::NoToken => write!(f, "no Cf-Access-Jwt-Assertion header"),
            Denied::Token(err) => write!(f, "{err}"),
            Denied::KeyFetch(err) => write!(f, "could not fetch Access keys: {err}"),
        }
    }
}

/// Verifies the request's Access token and says who sent it.
///
/// Local development: when `DEV_SKIP_ACCESS` is `"1"` (set only in the
/// uncommitted `.dev.vars`) *and* the request is addressed to localhost, the
/// caller is treated as the owner. A deployed Worker is never reached at
/// localhost, so the bypass can't open up production even if the variable
/// leaked into it.
pub async fn authenticate(req: &Request, env: &Env) -> Result<Caller, Denied> {
    if dev_bypass(req, env) {
        return Ok(Caller::Owner);
    }
    let cfg = config(env).ok_or(Denied::NotConfigured)?;
    let token = req
        .headers()
        .get("Cf-Access-Jwt-Assertion")
        .ok()
        .flatten()
        .ok_or(Denied::NoToken)?;
    let now_ms = Date::now().as_millis();
    let now_secs = i64::try_from(now_ms / 1000).unwrap_or(i64::MAX);

    let jwks = key_set(&cfg, now_ms, false).await?;
    match access::verify(&token, &jwks, &cfg, now_secs) {
        Err(ShelfError::UnknownSigningKey) => {
            let fresh = key_set(&cfg, now_ms, true).await?;
            access::verify(&token, &fresh, &cfg, now_secs).map_err(Denied::Token)
        }
        other => other.map_err(Denied::Token),
    }
}

/// True if a browser form post comes from the shelf's own pages.
///
/// Prefers `Sec-Fetch-Site`, which browsers set on every request whatever the
/// referrer policy. Falls back to comparing `Origin` for browsers without it.
/// (Under `Referrer-Policy: no-referrer`, browsers send `Origin: null` on
/// POSTs, which is why the pages use `same-origin` instead.)
pub fn same_origin(req: &Request) -> worker::Result<bool> {
    let headers = req.headers();
    if let Some(site) = headers.get("Sec-Fetch-Site")? {
        return Ok(site == "same-origin");
    }
    let own = req.url()?.origin().ascii_serialization();
    Ok(headers.get("Origin")?.is_some_and(|origin| origin == own))
}

fn dev_bypass(req: &Request, env: &Env) -> bool {
    let enabled = text_binding(env, "DEV_SKIP_ACCESS").as_deref() == Some("1");
    enabled && req.url().is_ok_and(|url| is_localhost(&url))
}

fn is_localhost(url: &Url) -> bool {
    matches!(url.host_str(), Some("localhost" | "127.0.0.1" | "[::1]"))
}

fn config(env: &Env) -> Option<AccessConfig> {
    Some(AccessConfig {
        team_domain: text_binding(env, "ACCESS_TEAM_DOMAIN")?,
        audience: text_binding(env, "ACCESS_AUD")?,
        owner_email: text_binding(env, "OWNER_EMAIL")?,
    })
}

/// Reads a secret, falling back to a plain variable; empty counts as missing.
fn text_binding(env: &Env, name: &str) -> Option<String> {
    let value = env
        .secret(name)
        .map(|s| s.to_string())
        .or_else(|_| env.var(name).map(|v| v.to_string()))
        .ok()?;
    (!value.trim().is_empty()).then_some(value)
}

async fn key_set(cfg: &AccessConfig, now_ms: u64, force: bool) -> Result<Jwks, Denied> {
    let cached = JWKS.with(|cell| {
        cell.borrow()
            .as_ref()
            .filter(|(_, fetched)| !force && now_ms.saturating_sub(*fetched) < JWKS_MAX_AGE_MS)
            .map(|(jwks, _)| jwks.clone())
    });
    if let Some(jwks) = cached {
        return Ok(jwks);
    }
    let jwks = fetch_key_set(cfg)
        .await
        .map_err(|e| Denied::KeyFetch(e.to_string()))?;
    JWKS.with(|cell| *cell.borrow_mut() = Some((jwks.clone(), now_ms)));
    Ok(jwks)
}

async fn fetch_key_set(cfg: &AccessConfig) -> worker::Result<Jwks> {
    let url = Url::parse(&cfg.certs_url())?;
    let mut response = Fetch::Url(url).send().await?;
    if response.status_code() != 200 {
        return Err(worker::Error::RustError(format!(
            "certs endpoint returned {}",
            response.status_code()
        )));
    }
    response.json::<Jwks>().await
}
