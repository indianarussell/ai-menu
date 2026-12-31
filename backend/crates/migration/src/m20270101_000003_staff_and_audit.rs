//! Staff, their devices and PIN tries, approvals and the audit log.

use sea_orm_migration::{prelude::*, schema::*};

#[derive(DeriveMigrationName)]
pub struct Migration;

#[async_trait::async_trait]
impl MigrationTrait for Migration {
    async fn up(&self, manager: &SchemaManager) -> Result<(), DbErr> {
        manager
            .create_table(
                Table::create()
                    .table(Staff::Table)
                    .col(uuid(Staff::Id).primary_key())
                    .col(uuid(Staff::OutletId))
                    .col(string_len(Staff::Name, 80))
                    .col(string_len(Staff::Role, 24))
                    .col(boolean(Staff::IsApprover))
                    .col(string_len(Staff::PinHash, 200))
                    .col(big_integer_null(Staff::ArchivedAt))
                    .col(integer(Staff::Version))
                    .foreign_key(&mut outlet_key("fk_staff_outlet", Staff::Table, Staff::OutletId))
                    .to_owned(),
            )
            .await?;

        manager
            .create_table(
                Table::create()
                    .table(Devices::Table)
                    .col(uuid(Devices::Id).primary_key())
                    .col(uuid(Devices::OutletId))
                    .col(string_len(Devices::Name, 80))
                    .col(string_len(Devices::TokenHash, 64))
                    .col(uuid_null(Devices::RegisteredBy))
                    .col(uuid_null(Devices::StaffId))
                    .col(big_integer_null(Devices::SignedInUntil))
                    .col(big_integer(Devices::LastUsedAt))
                    .col(big_integer_null(Devices::RevokedAt))
                    .col(big_integer(Devices::CreatedAt))
                    .foreign_key(&mut outlet_key(
                        "fk_devices_outlet",
                        Devices::Table,
                        Devices::OutletId,
                    ))
                    .to_owned(),
            )
            .await?;
        manager
            .create_index(
                Index::create()
                    .name("ux_devices_token")
                    .table(Devices::Table)
                    .col(Devices::TokenHash)
                    .unique()
                    .to_owned(),
            )
            .await?;

        manager
            .create_table(
                Table::create()
                    .table(DeviceCodes::Table)
                    .col(string_len(DeviceCodes::CodeHash, 64).primary_key())
                    .col(uuid(DeviceCodes::OutletId))
                    .col(uuid_null(DeviceCodes::CreatedBy))
                    .col(big_integer(DeviceCodes::ExpiresAt))
                    .col(big_integer_null(DeviceCodes::UsedAt))
                    .to_owned(),
            )
            .await?;

        manager
            .create_table(
                Table::create()
                    .table(PinAttempts::Table)
                    .col(uuid(PinAttempts::DeviceId))
                    .col(uuid(PinAttempts::StaffId))
                    .col(integer(PinAttempts::Failures))
                    .col(big_integer_null(PinAttempts::LockedUntil))
                    .col(integer(PinAttempts::Version))
                    .primary_key(
                        Index::create().col(PinAttempts::DeviceId).col(PinAttempts::StaffId),
                    )
                    .to_owned(),
            )
            .await?;

        manager
            .create_table(
                Table::create()
                    .table(ApprovalGrants::Table)
                    .col(uuid(ApprovalGrants::Id).primary_key())
                    .col(uuid(ApprovalGrants::OutletId))
                    .col(string_len(ApprovalGrants::Action, 40))
                    .col(uuid(ApprovalGrants::TargetId))
                    .col(big_integer(ApprovalGrants::AmountSen))
                    .col(uuid(ApprovalGrants::RequestedBy))
                    .col(uuid(ApprovalGrants::ApprovedBy))
                    .col(big_integer(ApprovalGrants::ExpiresAt))
                    .col(big_integer_null(ApprovalGrants::UsedAt))
                    .to_owned(),
            )
            .await?;

        manager
            .create_table(
                Table::create()
                    .table(AuditEntries::Table)
                    .col(uuid(AuditEntries::Id).primary_key())
                    .col(uuid(AuditEntries::OutletId))
                    .col(uuid_null(AuditEntries::ActorId))
                    .col(uuid_null(AuditEntries::ApproverId))
                    .col(uuid_null(AuditEntries::DeviceId))
                    .col(string_len(AuditEntries::Action, 60))
                    .col(string_len(AuditEntries::Target, 160))
                    .col(text_null(AuditEntries::BeforeValues))
                    .col(text_null(AuditEntries::AfterValues))
                    .col(date(AuditEntries::BusinessDate))
                    .col(big_integer(AuditEntries::CreatedAt))
                    .foreign_key(&mut outlet_key(
                        "fk_audit_entries_outlet",
                        AuditEntries::Table,
                        AuditEntries::OutletId,
                    ))
                    .to_owned(),
            )
            .await?;
        manager
            .create_index(
                Index::create()
                    .name("ix_audit_entries_day")
                    .table(AuditEntries::Table)
                    .col(AuditEntries::OutletId)
                    .col(AuditEntries::BusinessDate)
                    .col(AuditEntries::Id)
                    .to_owned(),
            )
            .await
    }

    async fn down(&self, manager: &SchemaManager) -> Result<(), DbErr> {
        let tables = [
            AuditEntries::Table.into_table_ref(),
            ApprovalGrants::Table.into_table_ref(),
            PinAttempts::Table.into_table_ref(),
            DeviceCodes::Table.into_table_ref(),
            Devices::Table.into_table_ref(),
            Staff::Table.into_table_ref(),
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
enum Staff {
    Table,
    Id,
    OutletId,
    Name,
    Role,
    IsApprover,
    PinHash,
    ArchivedAt,
    Version,
}

#[derive(DeriveIden)]
enum Devices {
    Table,
    Id,
    OutletId,
    Name,
    TokenHash,
    RegisteredBy,
    StaffId,
    SignedInUntil,
    LastUsedAt,
    RevokedAt,
    CreatedAt,
}

#[derive(DeriveIden)]
enum DeviceCodes {
    Table,
    CodeHash,
    OutletId,
    CreatedBy,
    ExpiresAt,
    UsedAt,
}

#[derive(DeriveIden)]
enum PinAttempts {
    Table,
    DeviceId,
    StaffId,
    Failures,
    LockedUntil,
    Version,
}

#[derive(DeriveIden)]
enum ApprovalGrants {
    Table,
    Id,
    OutletId,
    Action,
    TargetId,
    AmountSen,
    RequestedBy,
    ApprovedBy,
    ExpiresAt,
    UsedAt,
}

#[derive(DeriveIden)]
enum AuditEntries {
    Table,
    Id,
    OutletId,
    ActorId,
    ApproverId,
    DeviceId,
    Action,
    Target,
    BeforeValues,
    AfterValues,
    BusinessDate,
    CreatedAt,
}
