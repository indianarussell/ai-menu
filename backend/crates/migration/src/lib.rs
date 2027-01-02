//! Versioned migrations, written only with the `SchemaManager` builder. Never
//! edit one that has reached staging; add a new file instead.

pub use sea_orm_migration::prelude::*;

mod m20261230_000001_foundation;
mod m20261231_000002_menu_and_orders;
mod m20270101_000003_staff_and_audit;
mod m20270102_000004_tables_and_visits;
mod m20270103_000005_menu_depth_and_kitchen;
mod m20270104_000006_bills_and_shifts;
mod m20270105_000007_printing;

pub struct Migrator;

#[async_trait::async_trait]
impl MigratorTrait for Migrator {
    fn migrations() -> Vec<Box<dyn MigrationTrait>> {
        vec![
            Box::new(m20261230_000001_foundation::Migration),
            Box::new(m20261231_000002_menu_and_orders::Migration),
            Box::new(m20270101_000003_staff_and_audit::Migration),
            Box::new(m20270102_000004_tables_and_visits::Migration),
            Box::new(m20270103_000005_menu_depth_and_kitchen::Migration),
            Box::new(m20270104_000006_bills_and_shifts::Migration),
            Box::new(m20270105_000007_printing::Migration),
        ]
    }
}
