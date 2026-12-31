//! Zones, tables, visits with their phones and basket, and service requests.

use sea_orm_migration::{prelude::*, schema::*};

#[derive(DeriveMigrationName)]
pub struct Migration;

#[async_trait::async_trait]
impl MigrationTrait for Migration {
    async fn up(&self, manager: &SchemaManager) -> Result<(), DbErr> {
        manager
            .create_table(
                Table::create()
                    .table(Zones::Table)
                    .col(uuid(Zones::Id).primary_key())
                    .col(uuid(Zones::OutletId))
                    .col(string_len(Zones::Name, 60))
                    .col(big_integer_null(Zones::ArchivedAt))
                    .col(integer(Zones::Version))
                    .foreign_key(&mut outlet_key("fk_zones_outlet", Zones::Table, Zones::OutletId))
                    .to_owned(),
            )
            .await?;

        manager
            .create_table(
                Table::create()
                    .table(DiningTables::Table)
                    .col(uuid(DiningTables::Id).primary_key())
                    .col(uuid(DiningTables::OutletId))
                    .col(uuid(DiningTables::ZoneId))
                    .col(string_len(DiningTables::Label, 20))
                    .col(string_len(DiningTables::QrKey, 64))
                    .col(string_len(DiningTables::BaseStatus, 24))
                    .col(big_integer_null(DiningTables::ArchivedAt))
                    .col(integer(DiningTables::Version))
                    .foreign_key(
                        ForeignKey::create()
                            .name("fk_dining_tables_zone")
                            .from(DiningTables::Table, DiningTables::ZoneId)
                            .to(Zones::Table, Zones::Id),
                    )
                    .to_owned(),
            )
            .await?;
        manager
            .create_index(
                Index::create()
                    .name("ux_dining_tables_qr_key")
                    .table(DiningTables::Table)
                    .col(DiningTables::QrKey)
                    .unique()
                    .to_owned(),
            )
            .await?;

        manager
            .create_table(
                Table::create()
                    .table(TableSessions::Table)
                    .col(uuid(TableSessions::Id).primary_key())
                    .col(uuid(TableSessions::OutletId))
                    .col(string_len(TableSessions::Label, 20))
                    .col(string_len(TableSessions::Status, 24))
                    .col(uuid_null(TableSessions::MergedIntoId))
                    .col(date(TableSessions::BusinessDate))
                    .col(big_integer(TableSessions::OpenedAt))
                    .col(big_integer_null(TableSessions::ClosedAt))
                    .col(integer(TableSessions::Version))
                    .foreign_key(&mut outlet_key(
                        "fk_table_sessions_outlet",
                        TableSessions::Table,
                        TableSessions::OutletId,
                    ))
                    .to_owned(),
            )
            .await?;
        manager
            .create_index(
                Index::create()
                    .name("ix_table_sessions_status")
                    .table(TableSessions::Table)
                    .col(TableSessions::OutletId)
                    .col(TableSessions::Status)
                    .to_owned(),
            )
            .await?;

        // `open_table_key` is the table's ID while the visit is open, and NULL
        // afterwards. All three databases allow many NULLs in a unique index,
        // so a table can have many visits but only one open.
        manager
            .create_table(
                Table::create()
                    .table(SessionTables::Table)
                    .col(uuid(SessionTables::Id).primary_key())
                    .col(uuid(SessionTables::SessionId))
                    .col(uuid(SessionTables::TableId))
                    .col(uuid_null(SessionTables::OpenTableKey))
                    .col(big_integer(SessionTables::JoinedAt))
                    .col(big_integer_null(SessionTables::LeftAt))
                    .foreign_key(&mut session_key(
                        "fk_session_tables_session",
                        SessionTables::Table,
                        SessionTables::SessionId,
                    ))
                    .to_owned(),
            )
            .await?;
        manager
            .create_index(
                Index::create()
                    .name("ux_session_tables_open")
                    .table(SessionTables::Table)
                    .col(SessionTables::OpenTableKey)
                    .unique()
                    .to_owned(),
            )
            .await?;
        manager
            .create_index(
                Index::create()
                    .name("ix_session_tables_session")
                    .table(SessionTables::Table)
                    .col(SessionTables::SessionId)
                    .to_owned(),
            )
            .await?;

        manager
            .create_table(
                Table::create()
                    .table(Guests::Table)
                    .col(uuid(Guests::Id).primary_key())
                    .col(uuid(Guests::SessionId))
                    .col(string_len(Guests::TokenHash, 64))
                    .col(integer(Guests::GuestNumber))
                    .col(string_len(Guests::Nickname, 30))
                    .foreign_key(&mut session_key(
                        "fk_guests_session",
                        Guests::Table,
                        Guests::SessionId,
                    ))
                    .to_owned(),
            )
            .await?;
        manager
            .create_index(
                Index::create()
                    .name("ux_guests_token")
                    .table(Guests::Table)
                    .col(Guests::TokenHash)
                    .unique()
                    .to_owned(),
            )
            .await?;
        manager
            .create_index(
                Index::create()
                    .name("ix_guests_session")
                    .table(Guests::Table)
                    .col(Guests::SessionId)
                    .to_owned(),
            )
            .await?;

        manager
            .create_table(
                Table::create()
                    .table(BasketLines::Table)
                    .col(uuid(BasketLines::Id).primary_key())
                    .col(uuid(BasketLines::SessionId))
                    .col(uuid(BasketLines::GuestId))
                    .col(uuid(BasketLines::MenuItemId))
                    .col(integer(BasketLines::Quantity))
                    .col(string_len(BasketLines::Note, 200))
                    .col(boolean(BasketLines::FromAi))
                    .col(big_integer(BasketLines::AddedAt))
                    .foreign_key(&mut session_key(
                        "fk_basket_lines_session",
                        BasketLines::Table,
                        BasketLines::SessionId,
                    ))
                    .to_owned(),
            )
            .await?;
        manager
            .create_index(
                Index::create()
                    .name("ix_basket_lines_session")
                    .table(BasketLines::Table)
                    .col(BasketLines::SessionId)
                    .to_owned(),
            )
            .await?;

        manager
            .create_table(
                Table::create()
                    .table(ServiceRequests::Table)
                    .col(uuid(ServiceRequests::Id).primary_key())
                    .col(uuid(ServiceRequests::OutletId))
                    .col(uuid(ServiceRequests::SessionId))
                    .col(string_len(ServiceRequests::Kind, 24))
                    .col(big_integer(ServiceRequests::AskedAt))
                    .col(uuid_null(ServiceRequests::AcknowledgedBy))
                    .col(big_integer_null(ServiceRequests::AcknowledgedAt))
                    .foreign_key(&mut session_key(
                        "fk_service_requests_session",
                        ServiceRequests::Table,
                        ServiceRequests::SessionId,
                    ))
                    .to_owned(),
            )
            .await?;
        for (name, first, second) in [
            (
                "ix_service_requests_waiting",
                ServiceRequests::OutletId,
                ServiceRequests::AcknowledgedAt,
            ),
            ("ix_service_requests_session", ServiceRequests::SessionId, ServiceRequests::Kind),
        ] {
            manager
                .create_index(
                    Index::create()
                        .name(name)
                        .table(ServiceRequests::Table)
                        .col(first)
                        .col(second)
                        .to_owned(),
                )
                .await?;
        }

        manager
            .alter_table(
                Table::alter()
                    .table(OrderRounds::Table)
                    .add_column(uuid_null(OrderRounds::TableSessionId))
                    .to_owned(),
            )
            .await?;
        manager
            .create_index(
                Index::create()
                    .name("ix_order_rounds_session")
                    .table(OrderRounds::Table)
                    .col(OrderRounds::TableSessionId)
                    .to_owned(),
            )
            .await?;
        manager
            .alter_table(
                Table::alter()
                    .table(OrderLineItems::Table)
                    .add_column(uuid_null(OrderLineItems::GuestId))
                    .to_owned(),
            )
            .await
    }

    async fn down(&self, manager: &SchemaManager) -> Result<(), DbErr> {
        manager
            .alter_table(
                Table::alter()
                    .table(OrderLineItems::Table)
                    .drop_column(OrderLineItems::GuestId)
                    .to_owned(),
            )
            .await?;
        manager
            .drop_index(
                Index::drop().name("ix_order_rounds_session").table(OrderRounds::Table).to_owned(),
            )
            .await?;
        manager
            .alter_table(
                Table::alter()
                    .table(OrderRounds::Table)
                    .drop_column(OrderRounds::TableSessionId)
                    .to_owned(),
            )
            .await?;
        let tables = [
            ServiceRequests::Table.into_table_ref(),
            BasketLines::Table.into_table_ref(),
            Guests::Table.into_table_ref(),
            SessionTables::Table.into_table_ref(),
            TableSessions::Table.into_table_ref(),
            DiningTables::Table.into_table_ref(),
            Zones::Table.into_table_ref(),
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

fn session_key<T: Iden + 'static, C: Iden + 'static>(
    name: &str,
    table: T,
    column: C,
) -> ForeignKeyCreateStatement {
    ForeignKey::create()
        .name(name)
        .from(table, column)
        .to(TableSessions::Table, TableSessions::Id)
        .to_owned()
}

#[derive(DeriveIden)]
enum Outlets {
    Table,
    Id,
}

#[derive(DeriveIden)]
enum OrderRounds {
    Table,
    TableSessionId,
}

#[derive(DeriveIden)]
enum OrderLineItems {
    Table,
    GuestId,
}

#[derive(DeriveIden)]
enum Zones {
    Table,
    Id,
    OutletId,
    Name,
    ArchivedAt,
    Version,
}

#[derive(DeriveIden)]
enum DiningTables {
    Table,
    Id,
    OutletId,
    ZoneId,
    Label,
    QrKey,
    BaseStatus,
    ArchivedAt,
    Version,
}

#[derive(DeriveIden)]
enum TableSessions {
    Table,
    Id,
    OutletId,
    Label,
    Status,
    MergedIntoId,
    BusinessDate,
    OpenedAt,
    ClosedAt,
    Version,
}

#[derive(DeriveIden)]
enum SessionTables {
    Table,
    Id,
    SessionId,
    TableId,
    OpenTableKey,
    JoinedAt,
    LeftAt,
}

#[derive(DeriveIden)]
enum Guests {
    Table,
    Id,
    SessionId,
    TokenHash,
    GuestNumber,
    Nickname,
}

#[derive(DeriveIden)]
enum BasketLines {
    Table,
    Id,
    SessionId,
    GuestId,
    MenuItemId,
    Quantity,
    Note,
    FromAi,
    AddedAt,
}

#[derive(DeriveIden)]
enum ServiceRequests {
    Table,
    Id,
    OutletId,
    SessionId,
    Kind,
    AskedAt,
    AcknowledgedBy,
    AcknowledgedAt,
}
