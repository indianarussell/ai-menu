//! Settings, menu, orders, imported payments, retry keys and AI suggestions.

use sea_orm_migration::{prelude::*, schema::*};

#[derive(DeriveMigrationName)]
pub struct Migration;

#[async_trait::async_trait]
impl MigrationTrait for Migration {
    async fn up(&self, manager: &SchemaManager) -> Result<(), DbErr> {
        manager
            .create_table(
                Table::create()
                    .table(OutletSettings::Table)
                    .col(uuid(OutletSettings::OutletId))
                    .col(string_len(OutletSettings::SettingKey, 64))
                    .col(date(OutletSettings::EffectiveFrom))
                    .col(text(OutletSettings::Value))
                    .primary_key(
                        Index::create()
                            .col(OutletSettings::OutletId)
                            .col(OutletSettings::SettingKey)
                            .col(OutletSettings::EffectiveFrom),
                    )
                    .foreign_key(&mut outlet_key(
                        "fk_outlet_settings_outlet",
                        OutletSettings::Table,
                        OutletSettings::OutletId,
                    ))
                    .to_owned(),
            )
            .await?;

        manager
            .create_table(
                Table::create()
                    .table(MenuCategories::Table)
                    .col(uuid(MenuCategories::Id).primary_key())
                    .col(uuid(MenuCategories::OutletId))
                    .col(string_len(MenuCategories::Name, 60))
                    .col(integer(MenuCategories::Position))
                    .foreign_key(&mut outlet_key(
                        "fk_menu_categories_outlet",
                        MenuCategories::Table,
                        MenuCategories::OutletId,
                    ))
                    .to_owned(),
            )
            .await?;

        manager
            .create_table(
                Table::create()
                    .table(MenuItems::Table)
                    .col(uuid(MenuItems::Id).primary_key())
                    .col(uuid(MenuItems::OutletId))
                    .col(uuid(MenuItems::CategoryId))
                    .col(string_len_null(MenuItems::LegacyId, 120))
                    .col(string_len(MenuItems::Name, 120))
                    .col(text(MenuItems::Description))
                    .col(big_integer(MenuItems::PriceSen))
                    .col(integer(MenuItems::PrepMinutes))
                    .col(string_len(MenuItems::Remarks, 200))
                    .col(string_len(MenuItems::HalalStatus, 24))
                    .col(boolean(MenuItems::AllergensRecorded))
                    .col(string_len(MenuItems::TaxClass, 24))
                    .col(string_len_null(MenuItems::PhotoUrl, 500))
                    .col(string_len(MenuItems::Icon, 24))
                    .col(string_len(MenuItems::TintFrom, 7))
                    .col(string_len(MenuItems::TintTo, 7))
                    .col(boolean(MenuItems::IsBestSeller))
                    .col(boolean(MenuItems::IsTodaySpecial))
                    .col(boolean(MenuItems::IsAvailable))
                    .col(big_integer(MenuItems::Position))
                    .col(big_integer_null(MenuItems::ArchivedAt))
                    .col(integer(MenuItems::Version))
                    .foreign_key(
                        ForeignKey::create()
                            .name("fk_menu_items_category")
                            .from(MenuItems::Table, MenuItems::CategoryId)
                            .to(MenuCategories::Table, MenuCategories::Id),
                    )
                    .to_owned(),
            )
            .await?;
        manager
            .create_index(
                Index::create()
                    .name("ux_menu_items_legacy")
                    .table(MenuItems::Table)
                    .col(MenuItems::OutletId)
                    .col(MenuItems::LegacyId)
                    .unique()
                    .to_owned(),
            )
            .await?;

        manager
            .create_table(
                Table::create()
                    .table(ItemLabels::Table)
                    .col(uuid(ItemLabels::ItemId))
                    .col(string_len(ItemLabels::Kind, 16))
                    .col(integer(ItemLabels::Position))
                    .col(string_len(ItemLabels::Value, 80))
                    .primary_key(
                        Index::create()
                            .col(ItemLabels::ItemId)
                            .col(ItemLabels::Kind)
                            .col(ItemLabels::Position),
                    )
                    .foreign_key(
                        ForeignKey::create()
                            .name("fk_item_labels_item")
                            .from(ItemLabels::Table, ItemLabels::ItemId)
                            .to(MenuItems::Table, MenuItems::Id),
                    )
                    .to_owned(),
            )
            .await?;

        manager
            .create_table(
                Table::create()
                    .table(OrderRounds::Table)
                    .col(uuid(OrderRounds::Id).primary_key())
                    .col(uuid(OrderRounds::OutletId))
                    .col(big_integer(OrderRounds::OrderNumber))
                    .col(date(OrderRounds::BusinessDate))
                    .col(string_len(OrderRounds::TableLabel, 20))
                    .col(string_len_null(OrderRounds::GuestHash, 64))
                    .col(string_len(OrderRounds::Source, 24))
                    .col(string_len(OrderRounds::Status, 24))
                    .col(string_len(OrderRounds::CounterNote, 200))
                    .col(string_len_null(OrderRounds::VoidReason, 200))
                    .col(string_len_null(OrderRounds::LastEditSummary, 500))
                    .col(big_integer_null(OrderRounds::LastEditAt))
                    .col(big_integer(OrderRounds::CreatedAt))
                    .col(big_integer(OrderRounds::UpdatedAt))
                    .col(integer(OrderRounds::Version))
                    .foreign_key(&mut outlet_key(
                        "fk_order_rounds_outlet",
                        OrderRounds::Table,
                        OrderRounds::OutletId,
                    ))
                    .to_owned(),
            )
            .await?;
        for (name, columns) in [
            (
                "ix_order_rounds_day",
                vec![OrderRounds::OutletId, OrderRounds::BusinessDate, OrderRounds::Status],
            ),
            ("ix_order_rounds_status", vec![OrderRounds::OutletId, OrderRounds::Status]),
            ("ix_order_rounds_guest", vec![OrderRounds::GuestHash, OrderRounds::BusinessDate]),
        ] {
            let mut index = Index::create();
            index.name(name).table(OrderRounds::Table);
            for column in columns {
                index.col(column);
            }
            manager.create_index(index).await?;
        }

        manager
            .create_table(
                Table::create()
                    .table(OrderLineItems::Table)
                    .col(uuid(OrderLineItems::Id).primary_key())
                    .col(uuid(OrderLineItems::RoundId))
                    .col(integer(OrderLineItems::Position))
                    // No foreign key: imported orders can name a dish that no
                    // longer exists, and history must outlive the menu.
                    .col(uuid(OrderLineItems::MenuItemId))
                    .col(string_len(OrderLineItems::Name, 120))
                    .col(big_integer(OrderLineItems::UnitPriceSen))
                    .col(integer(OrderLineItems::Quantity))
                    .col(string_len(OrderLineItems::Note, 200))
                    .col(string_len(OrderLineItems::TaxClass, 24))
                    .col(string_len_null(OrderLineItems::SwappedFrom, 120))
                    .foreign_key(
                        ForeignKey::create()
                            .name("fk_order_line_items_round")
                            .from(OrderLineItems::Table, OrderLineItems::RoundId)
                            .to(OrderRounds::Table, OrderRounds::Id),
                    )
                    .to_owned(),
            )
            .await?;
        manager
            .create_index(
                Index::create()
                    .name("ix_order_line_items_round")
                    .table(OrderLineItems::Table)
                    .col(OrderLineItems::RoundId)
                    .to_owned(),
            )
            .await?;

        manager
            .create_table(
                Table::create()
                    .table(Payments::Table)
                    .col(uuid(Payments::Id).primary_key())
                    .col(uuid(Payments::OutletId))
                    .col(uuid_null(Payments::RoundId))
                    .col(string_len(Payments::Method, 24))
                    .col(big_integer(Payments::AmountSen))
                    .col(date(Payments::BusinessDate))
                    .col(big_integer(Payments::CreatedAt))
                    .foreign_key(&mut outlet_key(
                        "fk_payments_outlet",
                        Payments::Table,
                        Payments::OutletId,
                    ))
                    .to_owned(),
            )
            .await?;
        manager
            .create_index(
                Index::create()
                    .name("ix_payments_day")
                    .table(Payments::Table)
                    .col(Payments::OutletId)
                    .col(Payments::BusinessDate)
                    .to_owned(),
            )
            .await?;

        manager
            .create_table(
                Table::create()
                    .table(IdempotencyKeys::Table)
                    .col(string_len(IdempotencyKeys::Scope, 80))
                    .col(string_len(IdempotencyKeys::RequestKey, 64))
                    .col(string_len(IdempotencyKeys::BodyHash, 64))
                    .col(uuid(IdempotencyKeys::ResultId))
                    .col(big_integer(IdempotencyKeys::CreatedAt))
                    .primary_key(
                        Index::create()
                            .col(IdempotencyKeys::Scope)
                            .col(IdempotencyKeys::RequestKey),
                    )
                    .to_owned(),
            )
            .await?;

        manager
            .create_table(
                Table::create()
                    .table(AiSuggestions::Table)
                    .col(uuid(AiSuggestions::Id).primary_key())
                    .col(uuid(AiSuggestions::OutletId))
                    .col(string_len(AiSuggestions::GuestHash, 64))
                    .col(uuid(AiSuggestions::MenuItemId))
                    .col(string_len(AiSuggestions::Stage, 16))
                    .col(date(AiSuggestions::BusinessDate))
                    .col(big_integer(AiSuggestions::CreatedAt))
                    .to_owned(),
            )
            .await?;
        manager
            .create_index(
                Index::create()
                    .name("ix_ai_suggestions_guest")
                    .table(AiSuggestions::Table)
                    .col(AiSuggestions::GuestHash)
                    .col(AiSuggestions::BusinessDate)
                    .to_owned(),
            )
            .await?;
        manager
            .create_index(
                Index::create()
                    .name("ix_ai_suggestions_day")
                    .table(AiSuggestions::Table)
                    .col(AiSuggestions::OutletId)
                    .col(AiSuggestions::BusinessDate)
                    .to_owned(),
            )
            .await
    }

    async fn down(&self, manager: &SchemaManager) -> Result<(), DbErr> {
        let tables = [
            AiSuggestions::Table.into_table_ref(),
            IdempotencyKeys::Table.into_table_ref(),
            Payments::Table.into_table_ref(),
            OrderLineItems::Table.into_table_ref(),
            OrderRounds::Table.into_table_ref(),
            ItemLabels::Table.into_table_ref(),
            MenuItems::Table.into_table_ref(),
            MenuCategories::Table.into_table_ref(),
            OutletSettings::Table.into_table_ref(),
        ];
        for table in tables {
            manager.drop_table(Table::drop().table(table).to_owned()).await?;
        }
        Ok(())
    }
}

fn outlet_key<T: Iden + 'static, C: Iden + 'static>(
    name: &str,
    table: T,
    column: C,
) -> ForeignKeyCreateStatement {
    ForeignKey::create().name(name).from(table, column).to(Outlets::Table, Outlets::Id).to_owned()
}

#[derive(DeriveIden)]
enum Outlets {
    Table,
    Id,
}

#[derive(DeriveIden)]
enum OutletSettings {
    Table,
    OutletId,
    SettingKey,
    EffectiveFrom,
    Value,
}

#[derive(DeriveIden)]
enum MenuCategories {
    Table,
    Id,
    OutletId,
    Name,
    Position,
}

#[derive(DeriveIden)]
enum MenuItems {
    Table,
    Id,
    OutletId,
    CategoryId,
    LegacyId,
    Name,
    Description,
    PriceSen,
    PrepMinutes,
    Remarks,
    HalalStatus,
    AllergensRecorded,
    TaxClass,
    PhotoUrl,
    Icon,
    TintFrom,
    TintTo,
    IsBestSeller,
    IsTodaySpecial,
    IsAvailable,
    Position,
    ArchivedAt,
    Version,
}

#[derive(DeriveIden)]
enum ItemLabels {
    Table,
    ItemId,
    Kind,
    Position,
    Value,
}

#[derive(DeriveIden)]
enum OrderRounds {
    Table,
    Id,
    OutletId,
    OrderNumber,
    BusinessDate,
    TableLabel,
    GuestHash,
    Source,
    Status,
    CounterNote,
    VoidReason,
    LastEditSummary,
    LastEditAt,
    CreatedAt,
    UpdatedAt,
    Version,
}

#[derive(DeriveIden)]
enum OrderLineItems {
    Table,
    Id,
    RoundId,
    Position,
    MenuItemId,
    Name,
    UnitPriceSen,
    Quantity,
    Note,
    TaxClass,
    SwappedFrom,
}

#[derive(DeriveIden)]
enum Payments {
    Table,
    Id,
    OutletId,
    RoundId,
    Method,
    AmountSen,
    BusinessDate,
    CreatedAt,
}

#[derive(DeriveIden)]
enum IdempotencyKeys {
    Table,
    Scope,
    RequestKey,
    BodyHash,
    ResultId,
    CreatedAt,
}

#[derive(DeriveIden)]
enum AiSuggestions {
    Table,
    Id,
    OutletId,
    GuestHash,
    MenuItemId,
    Stage,
    BusinessDate,
    CreatedAt,
}
