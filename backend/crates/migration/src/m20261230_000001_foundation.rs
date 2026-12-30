//! Outlets, daily order numbers and the event outbox.
//!
//! Moments in time are `BIGINT` milliseconds since 1970 in UTC. The builder's
//! MySQL date columns keep whole seconds only, so a value would come back
//! different from the one saved.

use sea_orm_migration::{prelude::*, schema::*};

#[derive(DeriveMigrationName)]
pub struct Migration;

#[async_trait::async_trait]
impl MigrationTrait for Migration {
    async fn up(&self, manager: &SchemaManager) -> Result<(), DbErr> {
        manager
            .create_table(
                Table::create()
                    .table(Outlets::Table)
                    .col(uuid(Outlets::Id).primary_key())
                    .col(string_len(Outlets::Code, 40).unique_key())
                    .col(string_len(Outlets::Name, 80))
                    .col(string_len(Outlets::Timezone, 64))
                    .col(integer(Outlets::DayEndHour))
                    .col(big_integer(Outlets::MenuVersion))
                    .col(big_integer(Outlets::CreatedAt))
                    .col(integer(Outlets::Version))
                    .to_owned(),
            )
            .await?;

        manager
            .create_table(
                Table::create()
                    .table(DailyCounters::Table)
                    .col(uuid(DailyCounters::OutletId))
                    .col(date(DailyCounters::BusinessDate))
                    .col(big_integer(DailyCounters::LastValue))
                    .primary_key(
                        Index::create()
                            .col(DailyCounters::OutletId)
                            .col(DailyCounters::BusinessDate),
                    )
                    .foreign_key(
                        ForeignKey::create()
                            .name("fk_daily_counters_outlet")
                            .from(DailyCounters::Table, DailyCounters::OutletId)
                            .to(Outlets::Table, Outlets::Id),
                    )
                    .to_owned(),
            )
            .await?;

        manager
            .create_table(
                Table::create()
                    .table(Outbox::Table)
                    .col(uuid(Outbox::Id).primary_key())
                    .col(string_len(Outbox::Channel, 80))
                    .col(string_len(Outbox::Event, 64))
                    .col(uuid(Outbox::EntityId))
                    .col(integer(Outbox::EntityVersion))
                    .col(big_integer(Outbox::OccurredAt))
                    .col(big_integer_null(Outbox::PublishedAt))
                    .to_owned(),
            )
            .await?;

        manager
            .create_index(
                Index::create()
                    .name("ix_outbox_unpublished")
                    .table(Outbox::Table)
                    .col(Outbox::PublishedAt)
                    .col(Outbox::OccurredAt)
                    .to_owned(),
            )
            .await
    }

    async fn down(&self, manager: &SchemaManager) -> Result<(), DbErr> {
        manager.drop_table(Table::drop().table(Outbox::Table).to_owned()).await?;
        manager.drop_table(Table::drop().table(DailyCounters::Table).to_owned()).await?;
        manager.drop_table(Table::drop().table(Outlets::Table).to_owned()).await
    }
}

#[derive(DeriveIden)]
enum Outlets {
    Table,
    Id,
    Code,
    Name,
    Timezone,
    DayEndHour,
    MenuVersion,
    CreatedAt,
    Version,
}

#[derive(DeriveIden)]
enum DailyCounters {
    Table,
    OutletId,
    BusinessDate,
    LastValue,
}

#[derive(DeriveIden)]
enum Outbox {
    Table,
    Id,
    Channel,
    Event,
    EntityId,
    EntityVersion,
    OccurredAt,
    PublishedAt,
}
