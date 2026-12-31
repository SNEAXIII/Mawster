//! Cross-cutting building blocks: `shared` may be used by any domain, and knows none of them.

pub mod audit;
pub mod db;
pub mod error;
pub mod extract;
pub mod metrics;
pub mod openapi;
pub mod pyjson;
pub mod validation;
