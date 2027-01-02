//! Print programs, their printers, routing, and print jobs.

use sea_orm_migration::{prelude::*, schema::*};

#[derive(DeriveMigrationName)]
pub struct Migration;

#[async_trait::async_trait]
impl MigrationTrait for Migration {
    async fn up(&self, manager: &SchemaManager) -> Result<(), DbErr> {
        manager
            .create_table(
                Table::create()
                    .table(PrintAgents::Table)
                    .col(uuid(PrintAgents::Id).primary_key())
                    .col(uuid(PrintAgents::OutletId))
                    .col(string_len(PrintAgents::Name, 40))
                    .col(string_len(PrintAgents::TokenHash, 64).unique_key())
                    .col(string_len(PrintAgents::Program, 20))
                    .col(integer(PrintAgents::TicketFormat))
                    .col(big_integer(PrintAgents::LastSeenAt))
                    .col(big_integer_null(PrintAgents::RevokedAt))
                    .col(big_integer(PrintAgents::CreatedAt))
                    .foreign_key(&mut key(
                        "fk_print_agents_outlet",
                        (PrintAgents::Table, PrintAgents::OutletId),
                        (Outlets::Table, Outlets::Id),
                    ))
                    .to_owned(),
            )
            .await?;
        manager
            .create_table(
                Table::create()
                    .table(Printers::Table)
                    .col(uuid(Printers::Id).primary_key())
                    .col(uuid(Printers::OutletId))
                    .col(uuid(Printers::PrintAgentId))
                    .col(string_len(Printers::Name, 40))
                    .col(integer(Printers::PaperDots))
                    .col(string_len(Printers::Status, 24))
                    .col(big_integer_null(Printers::RemovedAt))
                    .foreign_key(&mut key(
                        "fk_printers_agent",
                        (Printers::Table, Printers::PrintAgentId),
                        (PrintAgents::Table, PrintAgents::Id),
                    ))
                    .to_owned(),
            )
            .await?;
        manager
            .create_table(
                Table::create()
                    .table(PrintRoutes::Table)
                    .col(uuid(PrintRoutes::OutletId))
                    .col(string_len(PrintRoutes::Purpose, 40))
                    .col(uuid(PrintRoutes::PrinterId))
                    .primary_key(
                        Index::create().col(PrintRoutes::OutletId).col(PrintRoutes::Purpose),
                    )
                    .foreign_key(&mut key(
                        "fk_print_routes_printer",
                        (PrintRoutes::Table, PrintRoutes::PrinterId),
                        (Printers::Table, Printers::Id),
                    ))
                    .to_owned(),
            )
            .await?;
        manager
            .create_table(
                Table::create()
                    .table(PrintJobs::Table)
                    .col(uuid(PrintJobs::Id).primary_key())
                    .col(uuid(PrintJobs::OutletId))
                    .col(uuid(PrintJobs::PrinterId))
                    .col(string_len(PrintJobs::Kind, 24))
                    .col(uuid(PrintJobs::RoundId))
                    .col(uuid(PrintJobs::TicketId))
                    .col(uuid_null(PrintJobs::StationId))
                    .col(string_len(PrintJobs::Label, 80))
                    .col(text(PrintJobs::Body))
                    .col(boolean(PrintJobs::IsCopy))
                    .col(boolean(PrintJobs::IsDuplicate))
                    .col(boolean(PrintJobs::IsBackup))
                    .col(string_len(PrintJobs::Status, 24))
                    .col(string_len_null(PrintJobs::Trouble, 24))
                    .col(big_integer_null(PrintJobs::ClaimedUntil))
                    .col(big_integer_null(PrintJobs::HandledAt))
                    .col(big_integer(PrintJobs::CreatedAt))
                    .col(integer(PrintJobs::Version))
                    .foreign_key(&mut key(
                        "fk_print_jobs_printer",
                        (PrintJobs::Table, PrintJobs::PrinterId),
                        (Printers::Table, Printers::Id),
                    ))
                    .to_owned(),
            )
            .await?;
        let indexes = [
            // What waits, and what went wrong.
            (
                "ix_print_jobs_status",
                vec![PrintJobs::OutletId, PrintJobs::Status, PrintJobs::CreatedAt],
            ),
            ("ix_print_jobs_ticket", vec![PrintJobs::TicketId]),
        ];
        for (name, columns) in indexes {
            let mut index = Index::create();
            index.name(name).table(PrintJobs::Table);
            for column in columns {
                index.col(column);
            }
            manager.create_index(index).await?;
        }
        Ok(())
    }

    async fn down(&self, manager: &SchemaManager) -> Result<(), DbErr> {
        for table in [
            PrintJobs::Table.into_table_ref(),
            PrintRoutes::Table.into_table_ref(),
            Printers::Table.into_table_ref(),
            PrintAgents::Table.into_table_ref(),
        ] {
            manager.drop_table(Table::drop().table(table).to_owned()).await?;
        }
        Ok(())
    }
}

fn key<T: IntoIden, C: IntoIden, U: IntoIden, D: IntoIden>(
    name: &str,
    (table, column): (T, C),
    (other, id): (U, D),
) -> ForeignKeyCreateStatement {
    let mut key = ForeignKey::create();
    key.name(name).from(table, column).to(other, id);
    key
}

#[derive(DeriveIden)]
enum Outlets {
    Table,
    Id,
}

#[derive(DeriveIden)]
enum PrintAgents {
    Table,
    Id,
    OutletId,
    Name,
    TokenHash,
    Program,
    TicketFormat,
    LastSeenAt,
    RevokedAt,
    CreatedAt,
}

#[derive(DeriveIden)]
enum Printers {
    Table,
    Id,
    OutletId,
    PrintAgentId,
    Name,
    PaperDots,
    Status,
    RemovedAt,
}

#[derive(DeriveIden)]
enum PrintRoutes {
    Table,
    OutletId,
    Purpose,
    PrinterId,
}

#[derive(DeriveIden)]
enum PrintJobs {
    Table,
    Id,
    OutletId,
    PrinterId,
    Kind,
    RoundId,
    TicketId,
    StationId,
    Label,
    Body,
    IsCopy,
    IsDuplicate,
    IsBackup,
    Status,
    Trouble,
    ClaimedUntil,
    HandledAt,
    CreatedAt,
    Version,
}
