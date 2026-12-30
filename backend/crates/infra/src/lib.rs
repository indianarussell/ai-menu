//! Adapters: SeaORM, Redis and configuration. Entities never leave this crate.

pub mod config;
pub mod db;
pub mod dialect;
mod entities;
pub mod event_bus;
mod repositories;
pub mod self_check;
pub mod sql_count;

pub use config::{Config, ConfigError};
pub use db::Database;
