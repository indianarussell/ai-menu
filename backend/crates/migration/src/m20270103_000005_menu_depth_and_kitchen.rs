//! Stations, option groups, portions and kitchen tickets.
//!
//! Sizes, combos and translations are JSON inside the dish's own row, and the
//! choices of an order inside its line. Each is only ever read and written
//! together with that row, and never searched. MySQL allows no default on a
//! text column, so they are empty (NULL) for older rows.

use sea_orm_migration::{prelude::*, schema::*};

#[derive(DeriveMigrationName)]
pub struct Migration;

#[async_trait::async_trait]
impl MigrationTrait for Migration {
    async fn up(&self, manager: &SchemaManager) -> Result<(), DbErr> {
        manager
            .create_table(
                Table::create()
                    .table(Stations::Table)
                    .col(uuid(Stations::Id).primary_key())
                    .col(uuid(Stations::OutletId))
                    .col(string_len(Stations::Name, 40))
                    .col(big_integer_null(Stations::ArchivedAt))
                    .col(integer(Stations::Version))
                    .foreign_key(&mut outlet_key(
                        "fk_stations_outlet",
                        Stations::Table,
                        Stations::OutletId,
                    ))
                    .to_owned(),
            )
            .await?;
        manager
            .create_table(
                Table::create()
                    .table(OptionGroups::Table)
                    .col(uuid(OptionGroups::Id).primary_key())
                    .col(uuid(OptionGroups::OutletId))
                    .col(string_len(OptionGroups::Name, 80))
                    .col(integer(OptionGroups::MinChoices))
                    .col(integer(OptionGroups::MaxChoices))
                    .col(text(OptionGroups::Choices))
                    .col(big_integer_null(OptionGroups::ArchivedAt))
                    .col(integer(OptionGroups::Version))
                    .foreign_key(&mut outlet_key(
                        "fk_option_groups_outlet",
                        OptionGroups::Table,
                        OptionGroups::OutletId,
                    ))
                    .to_owned(),
            )
            .await?;
        manager
            .create_table(
                Table::create()
                    .table(DailyPortions::Table)
                    .col(uuid(DailyPortions::MenuItemId))
                    .col(date(DailyPortions::BusinessDate))
                    .col(uuid(DailyPortions::OutletId))
                    .col(integer(DailyPortions::PortionsLeft))
                    .primary_key(
                        Index::create()
                            .col(DailyPortions::MenuItemId)
                            .col(DailyPortions::BusinessDate),
                    )
                    .to_owned(),
            )
            .await?;
        manager
            .create_index(
                Index::create()
                    .name("ix_daily_portions_day")
                    .table(DailyPortions::Table)
                    .col(DailyPortions::OutletId)
                    .col(DailyPortions::BusinessDate)
                    .to_owned(),
            )
            .await?;
        manager
            .create_table(
                Table::create()
                    .table(KitchenTickets::Table)
                    .col(uuid(KitchenTickets::Id).primary_key())
                    .col(uuid(KitchenTickets::OutletId))
                    .col(uuid(KitchenTickets::RoundId))
                    .col(uuid_null(KitchenTickets::StationId))
                    .col(string_len(KitchenTickets::Status, 24))
                    .col(text(KitchenTickets::Lines))
                    .col(integer(KitchenTickets::PrepMinutes))
                    .col(big_integer(KitchenTickets::CreatedAt))
                    .col(big_integer_null(KitchenTickets::StartedAt))
                    .col(big_integer_null(KitchenTickets::ReadyAt))
                    .col(big_integer_null(KitchenTickets::DismissedAt))
                    .col(integer(KitchenTickets::Version))
                    .foreign_key(
                        ForeignKey::create()
                            .name("fk_kitchen_tickets_round")
                            .from(KitchenTickets::Table, KitchenTickets::RoundId)
                            .to(OrderRounds::Table, OrderRounds::Id),
                    )
                    .to_owned(),
            )
            .await?;
        manager
            .create_index(
                Index::create()
                    .name("ix_kitchen_tickets_round")
                    .table(KitchenTickets::Table)
                    .col(KitchenTickets::RoundId)
                    .to_owned(),
            )
            .await?;
        manager
            .create_index(
                Index::create()
                    .name("ix_kitchen_tickets_open")
                    .table(KitchenTickets::Table)
                    .col(KitchenTickets::OutletId)
                    .col(KitchenTickets::Status)
                    .col(KitchenTickets::CreatedAt)
                    .to_owned(),
            )
            .await?;

        // One at a time, because SQLite adds one column per statement.
        for (table, column) in [
            (MenuItems::Table.into_iden(), uuid_null(MenuItems::StationId)),
            (MenuItems::Table.into_iden(), text_null(MenuItems::Extras)),
            (MenuCategories::Table.into_iden(), text_null(MenuCategories::NameIn)),
            (OrderLineItems::Table.into_iden(), text_null(OrderLineItems::Choices)),
            (BasketLines::Table.into_iden(), text_null(BasketLines::Wanted)),
            (OrderRounds::Table.into_iden(), boolean(OrderRounds::IsRush).default(false).take()),
            (OrderRounds::Table.into_iden(), integer_null(OrderRounds::EstimateMinutes)),
            (
                Outlets::Table.into_iden(),
                string_len(Outlets::ServiceMode, 24).default("normal").take(),
            ),
            (Outlets::Table.into_iden(), integer(Outlets::ExtraMinutes).default(0).take()),
            (Outlets::Table.into_iden(), big_integer_null(Outlets::ServiceUntil)),
        ] {
            let mut change = Table::alter();
            manager.alter_table(change.table(table).add_column(column).to_owned()).await?;
        }
        Ok(())
    }

    async fn down(&self, manager: &SchemaManager) -> Result<(), DbErr> {
        for (table, column) in [
            (Outlets::Table.into_iden(), Outlets::ServiceUntil.into_iden()),
            (Outlets::Table.into_iden(), Outlets::ExtraMinutes.into_iden()),
            (Outlets::Table.into_iden(), Outlets::ServiceMode.into_iden()),
            (OrderRounds::Table.into_iden(), OrderRounds::EstimateMinutes.into_iden()),
            (OrderRounds::Table.into_iden(), OrderRounds::IsRush.into_iden()),
            (BasketLines::Table.into_iden(), BasketLines::Wanted.into_iden()),
            (OrderLineItems::Table.into_iden(), OrderLineItems::Choices.into_iden()),
            (MenuCategories::Table.into_iden(), MenuCategories::NameIn.into_iden()),
            (MenuItems::Table.into_iden(), MenuItems::Extras.into_iden()),
            (MenuItems::Table.into_iden(), MenuItems::StationId.into_iden()),
        ] {
            let mut change = Table::alter();
            manager.alter_table(change.table(table).drop_column(column).to_owned()).await?;
        }
        for table in [
            KitchenTickets::Table.into_table_ref(),
            DailyPortions::Table.into_table_ref(),
            OptionGroups::Table.into_table_ref(),
            Stations::Table.into_table_ref(),
        ] {
            manager.drop_table(Table::drop().table(table).to_owned()).await?;
        }
        Ok(())
    }
}

fn outlet_key<T: IntoIden, C: IntoIden>(
    name: &str,
    table: T,
    column: C,
) -> ForeignKeyCreateStatement {
    ForeignKey::create()
        .name(name)
        .from(table.into_iden(), column.into_iden())
        .to(Outlets::Table, Outlets::Id)
        .to_owned()
}

#[derive(DeriveIden)]
enum Outlets {
    Table,
    Id,
    ServiceMode,
    ExtraMinutes,
    ServiceUntil,
}

#[derive(DeriveIden)]
enum MenuCategories {
    Table,
    NameIn,
}

#[derive(DeriveIden)]
enum MenuItems {
    Table,
    StationId,
    Extras,
}

#[derive(DeriveIden)]
enum OrderRounds {
    Table,
    Id,
    IsRush,
    EstimateMinutes,
}

#[derive(DeriveIden)]
enum OrderLineItems {
    Table,
    Choices,
}

#[derive(DeriveIden)]
enum BasketLines {
    Table,
    Wanted,
}

#[derive(DeriveIden)]
enum Stations {
    Table,
    Id,
    OutletId,
    Name,
    ArchivedAt,
    Version,
}

#[derive(DeriveIden)]
enum OptionGroups {
    Table,
    Id,
    OutletId,
    Name,
    MinChoices,
    MaxChoices,
    Choices,
    ArchivedAt,
    Version,
}

#[derive(DeriveIden)]
enum DailyPortions {
    Table,
    MenuItemId,
    BusinessDate,
    OutletId,
    PortionsLeft,
}

#[derive(DeriveIden)]
enum KitchenTickets {
    Table,
    Id,
    OutletId,
    RoundId,
    StationId,
    Status,
    Lines,
    PrepMinutes,
    CreatedAt,
    StartedAt,
    ReadyAt,
    DismissedAt,
    Version,
}
