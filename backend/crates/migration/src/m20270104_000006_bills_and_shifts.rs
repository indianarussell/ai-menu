//! Bills, payments on them, refunds, and cashier shifts.
//!
//! The lines, taxes and parts of a bill are text inside its row, like the
//! choices of an order: they are a frozen copy, always read together. What a
//! report filters by has a column of its own.

use sea_orm_migration::{prelude::*, schema::*, sea_orm::DbBackend};

#[derive(DeriveMigrationName)]
pub struct Migration;

#[async_trait::async_trait]
impl MigrationTrait for Migration {
    async fn up(&self, manager: &SchemaManager) -> Result<(), DbErr> {
        // MySQL's TEXT holds 64 kB, which a bill for a very large party can
        // pass. The other two have no limit.
        let mut lines = text(Bills::Lines);
        if manager.get_database_backend() == DbBackend::MySql {
            lines = ColumnDef::new(Bills::Lines).custom(Alias::new("mediumtext")).not_null().take();
        }
        manager
            .create_table(
                Table::create()
                    .table(Bills::Table)
                    .col(uuid(Bills::Id).primary_key())
                    .col(uuid(Bills::OutletId))
                    .col(uuid(Bills::TableSessionId))
                    .col(big_integer(Bills::BillNumber))
                    .col(string_len(Bills::Label, 20))
                    .col(boolean(Bills::IsTakeaway))
                    .col(string_len(Bills::Status, 24))
                    .col(text(Bills::Pricing))
                    .col(lines)
                    .col(text_null(Bills::Discount))
                    .col(big_integer(Bills::GrossSen))
                    .col(big_integer(Bills::DiscountSen))
                    .col(big_integer(Bills::NetSen))
                    .col(big_integer(Bills::ServiceChargeSen))
                    .col(text(Bills::Taxes))
                    .col(big_integer(Bills::TotalSen))
                    .col(string_len(Bills::SplitKind, 24))
                    .col(text(Bills::Parts))
                    .col(big_integer(Bills::RoundingSen))
                    .col(date(Bills::BusinessDate))
                    .col(uuid_null(Bills::IssuedBy))
                    .col(big_integer(Bills::IssuedAt))
                    .col(big_integer_null(Bills::SettledAt))
                    .col(date_null(Bills::SettledOn))
                    .col(uuid_null(Bills::SettledShiftId))
                    .col(integer(Bills::Version))
                    .foreign_key(&mut key(
                        "fk_bills_session",
                        (Bills::Table, Bills::TableSessionId),
                        (TableSessions::Table, TableSessions::Id),
                    ))
                    .to_owned(),
            )
            .await?;
        manager
            .create_table(
                Table::create()
                    .table(Shifts::Table)
                    .col(uuid(Shifts::Id).primary_key())
                    .col(uuid(Shifts::OutletId))
                    .col(string_len_null(Shifts::OpenDrawerKey, 80))
                    .col(string_len(Shifts::Status, 24))
                    .col(big_integer(Shifts::FloatSen))
                    .col(uuid(Shifts::OpenedBy))
                    .col(big_integer(Shifts::OpenedAt))
                    .col(date(Shifts::BusinessDate))
                    .col(big_integer_null(Shifts::CountedSen))
                    .col(uuid_null(Shifts::CountedBy))
                    .col(big_integer_null(Shifts::CountedAt))
                    .col(text_null(Shifts::Report))
                    .col(big_integer_null(Shifts::ClosedAt))
                    .col(integer(Shifts::Version))
                    .foreign_key(&mut key(
                        "fk_shifts_outlet",
                        (Shifts::Table, Shifts::OutletId),
                        (Outlets::Table, Outlets::Id),
                    ))
                    .to_owned(),
            )
            .await?;
        manager
            .create_table(
                Table::create()
                    .table(CashMovements::Table)
                    .col(uuid(CashMovements::Id).primary_key())
                    .col(uuid(CashMovements::ShiftId))
                    .col(string_len(CashMovements::Kind, 24))
                    .col(big_integer(CashMovements::AmountSen))
                    .col(string_len(CashMovements::Reason, 200))
                    .col(uuid(CashMovements::CreatedBy))
                    .col(big_integer(CashMovements::CreatedAt))
                    .foreign_key(&mut key(
                        "fk_cash_movements_shift",
                        (CashMovements::Table, CashMovements::ShiftId),
                        (Shifts::Table, Shifts::Id),
                    ))
                    .to_owned(),
            )
            .await?;
        manager
            .create_table(
                Table::create()
                    .table(ShiftCorrections::Table)
                    .col(uuid(ShiftCorrections::Id).primary_key())
                    .col(uuid(ShiftCorrections::ShiftId))
                    .col(big_integer(ShiftCorrections::CountedSen))
                    .col(string_len(ShiftCorrections::Reason, 200))
                    .col(uuid(ShiftCorrections::CreatedBy))
                    .col(uuid_null(ShiftCorrections::ApprovedBy))
                    .col(big_integer(ShiftCorrections::CreatedAt))
                    .foreign_key(&mut key(
                        "fk_shift_corrections_shift",
                        (ShiftCorrections::Table, ShiftCorrections::ShiftId),
                        (Shifts::Table, Shifts::Id),
                    ))
                    .to_owned(),
            )
            .await?;
        manager
            .create_table(
                Table::create()
                    .table(Refunds::Table)
                    .col(uuid(Refunds::Id).primary_key())
                    .col(uuid(Refunds::OutletId))
                    .col(uuid(Refunds::BillId))
                    .col(uuid(Refunds::PaymentId))
                    .col(uuid(Refunds::ShiftId))
                    .col(string_len(Refunds::Method, 24))
                    .col(big_integer(Refunds::AmountSen))
                    .col(big_integer(Refunds::RoundingSen))
                    .col(boolean(Refunds::IsUndo))
                    .col(string_len(Refunds::Reason, 200))
                    .col(uuid(Refunds::GivenBy))
                    .col(uuid_null(Refunds::ApprovedBy))
                    .col(date(Refunds::BusinessDate))
                    .col(big_integer(Refunds::CreatedAt))
                    .foreign_key(&mut key(
                        "fk_refunds_payment",
                        (Refunds::Table, Refunds::PaymentId),
                        (Payments::Table, Payments::Id),
                    ))
                    .to_owned(),
            )
            .await?;

        // One at a time, because SQLite adds one column per statement.
        for (table, column) in [
            (Outlets::Table.into_iden(), big_integer(Outlets::LastBillNumber).default(0).take()),
            (OrderRounds::Table.into_iden(), uuid_null(OrderRounds::BillId)),
            (
                OrderRounds::Table.into_iden(),
                boolean(OrderRounds::IsTakeaway).default(false).take(),
            ),
            (OrderRounds::Table.into_iden(), big_integer_null(OrderRounds::VoidedSen)),
            (Payments::Table.into_iden(), uuid_null(Payments::BillId)),
            (Payments::Table.into_iden(), uuid_null(Payments::ShiftId)),
            (Payments::Table.into_iden(), integer(Payments::Part).default(0).take()),
            (Payments::Table.into_iden(), big_integer(Payments::RoundingSen).default(0).take()),
            (Payments::Table.into_iden(), big_integer_null(Payments::TenderedSen)),
            (Payments::Table.into_iden(), string_len(Payments::Reference, 80).default("").take()),
            (Payments::Table.into_iden(), uuid_null(Payments::TakenBy)),
            (Payments::Table.into_iden(), big_integer_null(Payments::VoidedAt)),
            (Payments::Table.into_iden(), uuid_null(Payments::VoidedBy)),
            (Payments::Table.into_iden(), string_len_null(Payments::VoidReason, 200)),
        ] {
            let mut change = Table::alter();
            manager.alter_table(change.table(table).add_column(column).to_owned()).await?;
        }

        for index in [
            index("ux_bills_number", Bills::Table, [Bills::OutletId, Bills::BillNumber]).unique(),
            &mut index("ix_bills_session", Bills::Table, [Bills::TableSessionId]),
            &mut index("ix_bills_status", Bills::Table, [Bills::OutletId, Bills::Status]),
            &mut index("ix_bills_settled", Bills::Table, [Bills::OutletId, Bills::SettledOn]),
            &mut index("ix_bills_shift", Bills::Table, [Bills::SettledShiftId]),
            index("ux_shifts_open_drawer", Shifts::Table, [Shifts::OpenDrawerKey]).unique(),
            &mut index("ix_shifts_outlet", Shifts::Table, [Shifts::OutletId, Shifts::OpenedAt]),
            &mut index("ix_payments_bill", Payments::Table, [Payments::BillId]),
            &mut index("ix_payments_shift", Payments::Table, [Payments::ShiftId]),
            &mut index("ix_refunds_bill", Refunds::Table, [Refunds::BillId]),
            &mut index("ix_refunds_shift", Refunds::Table, [Refunds::ShiftId]),
            &mut index(
                "ix_refunds_day",
                Refunds::Table,
                [Refunds::OutletId, Refunds::BusinessDate],
            ),
        ] {
            manager.create_index(index.to_owned()).await?;
        }
        Ok(())
    }

    async fn down(&self, manager: &SchemaManager) -> Result<(), DbErr> {
        for name in ["ix_payments_shift", "ix_payments_bill"] {
            let drop = Index::drop().name(name).table(Payments::Table).to_owned();
            manager.drop_index(drop).await?;
        }
        for (table, column) in [
            (Payments::Table.into_iden(), Payments::VoidReason.into_iden()),
            (Payments::Table.into_iden(), Payments::VoidedBy.into_iden()),
            (Payments::Table.into_iden(), Payments::VoidedAt.into_iden()),
            (Payments::Table.into_iden(), Payments::TakenBy.into_iden()),
            (Payments::Table.into_iden(), Payments::Reference.into_iden()),
            (Payments::Table.into_iden(), Payments::TenderedSen.into_iden()),
            (Payments::Table.into_iden(), Payments::RoundingSen.into_iden()),
            (Payments::Table.into_iden(), Payments::Part.into_iden()),
            (Payments::Table.into_iden(), Payments::ShiftId.into_iden()),
            (Payments::Table.into_iden(), Payments::BillId.into_iden()),
            (OrderRounds::Table.into_iden(), OrderRounds::VoidedSen.into_iden()),
            (OrderRounds::Table.into_iden(), OrderRounds::IsTakeaway.into_iden()),
            (OrderRounds::Table.into_iden(), OrderRounds::BillId.into_iden()),
            (Outlets::Table.into_iden(), Outlets::LastBillNumber.into_iden()),
        ] {
            let mut change = Table::alter();
            manager.alter_table(change.table(table).drop_column(column).to_owned()).await?;
        }
        for table in [
            Refunds::Table.into_table_ref(),
            ShiftCorrections::Table.into_table_ref(),
            CashMovements::Table.into_table_ref(),
            Shifts::Table.into_table_ref(),
            Bills::Table.into_table_ref(),
        ] {
            manager.drop_table(Table::drop().table(table).to_owned()).await?;
        }
        Ok(())
    }
}

fn index<T: IntoIden, C: IntoIden, const N: usize>(
    name: &str,
    table: T,
    columns: [C; N],
) -> IndexCreateStatement {
    let mut index = Index::create();
    index.name(name).table(table.into_iden());
    for column in columns {
        index.col(column.into_iden());
    }
    index
}

fn key<T: IntoIden, C: IntoIden, U: IntoIden, D: IntoIden>(
    name: &str,
    from: (T, C),
    to: (U, D),
) -> ForeignKeyCreateStatement {
    ForeignKey::create()
        .name(name)
        .from(from.0.into_iden(), from.1.into_iden())
        .to(to.0.into_iden(), to.1.into_iden())
        .to_owned()
}

#[derive(DeriveIden)]
enum Bills {
    Table,
    Id,
    OutletId,
    TableSessionId,
    BillNumber,
    Label,
    IsTakeaway,
    Status,
    Pricing,
    Lines,
    Discount,
    GrossSen,
    DiscountSen,
    NetSen,
    ServiceChargeSen,
    Taxes,
    TotalSen,
    SplitKind,
    Parts,
    RoundingSen,
    BusinessDate,
    IssuedBy,
    IssuedAt,
    SettledAt,
    SettledOn,
    SettledShiftId,
    Version,
}

#[derive(DeriveIden)]
enum Shifts {
    Table,
    Id,
    OutletId,
    OpenDrawerKey,
    Status,
    FloatSen,
    OpenedBy,
    OpenedAt,
    BusinessDate,
    CountedSen,
    CountedBy,
    CountedAt,
    Report,
    ClosedAt,
    Version,
}

#[derive(DeriveIden)]
enum CashMovements {
    Table,
    Id,
    ShiftId,
    Kind,
    AmountSen,
    Reason,
    CreatedBy,
    CreatedAt,
}

#[derive(DeriveIden)]
enum ShiftCorrections {
    Table,
    Id,
    ShiftId,
    CountedSen,
    Reason,
    CreatedBy,
    ApprovedBy,
    CreatedAt,
}

#[derive(DeriveIden)]
enum Refunds {
    Table,
    Id,
    OutletId,
    BillId,
    PaymentId,
    ShiftId,
    Method,
    AmountSen,
    RoundingSen,
    IsUndo,
    Reason,
    GivenBy,
    ApprovedBy,
    BusinessDate,
    CreatedAt,
}

#[derive(DeriveIden)]
enum Payments {
    Table,
    Id,
    BillId,
    ShiftId,
    Part,
    RoundingSen,
    TenderedSen,
    Reference,
    TakenBy,
    VoidedAt,
    VoidedBy,
    VoidReason,
}

#[derive(DeriveIden)]
enum OrderRounds {
    Table,
    BillId,
    IsTakeaway,
    VoidedSen,
}

#[derive(DeriveIden)]
enum Outlets {
    Table,
    Id,
    LastBillNumber,
}

#[derive(DeriveIden)]
enum TableSessions {
    Table,
    Id,
}
