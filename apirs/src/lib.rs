#![recursion_limit = "256"]
//! Mawster API.
//!
//! Exposed as a library so the integration tests can build the exact router the binary serves.

pub mod app;
pub mod auth;
pub mod config;
pub mod controllers;
pub mod dto;
pub mod enums;
pub mod errors;
pub mod extractors;
pub mod models;
pub mod repositories;
pub mod services;
pub mod shared;
pub mod state;

pub use app::build_app;
pub use config::Config;
pub use state::AppState;
