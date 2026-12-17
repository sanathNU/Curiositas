//! The one error type for everything in `shelf-core`.

use thiserror::Error;

/// Why a piece of input or an access token was refused.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum ShelfError {
    /// A required field was empty after trimming.
    #[error("{field} must not be empty")]
    Empty { field: &'static str },

    /// A field was longer than the shelf stores.
    #[error("{field} is longer than {max} characters")]
    TooLong { field: &'static str, max: usize },

    /// An identifier sent by a client has the wrong shape.
    #[error("{field} must be 1 to 64 letters, digits, '-' or '_'")]
    BadId { field: &'static str },

    /// The text did not parse as a URL.
    #[error("not a valid URL: {0}")]
    InvalidUrl(String),

    /// The URL parsed, but its scheme is not `http` or `https`.
    #[error("unsupported URL scheme `{0}`; only http and https links are stored")]
    UnsupportedScheme(String),

    /// The Access token is not shaped like a JWT we can read.
    #[error("malformed access token: {0}")]
    MalformedToken(&'static str),

    /// The token names a signing key that is not in the current key set.
    /// The caller should refresh the key set once and retry.
    #[error("access token signed with an unknown key")]
    UnknownSigningKey,

    /// The token is well formed but must not be accepted.
    #[error("access token rejected: {0}")]
    TokenRejected(&'static str),
}
