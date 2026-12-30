//! Versioned migrations, written only with the `SchemaManager` builder. Never
//! edit one that has reached staging; add a new file instead.

pub use sea_orm_migration::prelude::*;

mod m20261230_000001_foundation;

pub struct Migrator;

#[async_trait::async_trait]
impl MigratorTrait for Migrator {
    fn migrations() -> Vec<Box<dyn MigrationTrait>> {
        vec![Box::new(m20261230_000001_foundation::Migration)]
    }
}
