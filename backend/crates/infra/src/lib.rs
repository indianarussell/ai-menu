//! Adapters: SeaORM, Redis, Gemini, weather, photo storage and configuration. Entities never leave this crate.

pub mod config;
pub mod db;
pub mod dialect;
mod entities;
pub mod event_bus;
pub mod gemini;
pub mod http;
pub mod legacy;
pub mod pins;
pub mod redis_link;
mod repositories;
pub mod self_check;
pub mod shared_store;
pub mod sql_count;
pub mod storage;
pub mod weather;

pub use config::{Config, ConfigError};
pub use db::Database;
