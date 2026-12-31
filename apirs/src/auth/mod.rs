//! Authentication mechanism: tokens in, payload out.
//!
//! A leaf: it touches no table and knows no domain, so any domain may depend on it.

pub mod cookie;
pub mod error;
pub mod extractor;
pub mod jwt;

pub use error::AuthError;
pub use extractor::TokenPayload;
pub use jwt::JwtCodec;
