//! Staff, devices, approvals and the audit log.

use async_trait::async_trait;
use chrono::{DateTime, Utc};
use domain::{
    ApprovalAction, ApprovalGrant, ApprovalRepository, AuditEntry, AuditLog, BusinessDate, Device,
    DeviceId, DeviceRepository, GrantId, MoneySen, OutletId, PinAttempts, RepoError, StaffId,
    StaffMember, StaffRepository,
};
use sea_orm::{ActiveValue::Set, ConnectionTrait, QueryOrder, QuerySelect, entity::prelude::*};

use super::SeaRepositories;
use crate::{
    dialect::classify,
    entities::{
        approval_grant, audit_entry, device, device_code, from_ms, parsed, pin_attempt, staff,
        to_ms,
    },
};

fn member(row: staff::Model) -> Result<StaffMember, RepoError> {
    Ok(StaffMember {
        id: StaffId(row.id),
        name: row.name,
        role: parsed("staff.role", &row.role)?,
        is_approver: row.is_approver,
        pin_hash: row.pin_hash,
        archived_at: row.archived_at.map(from_ms).transpose()?,
        version: row.version,
    })
}

#[async_trait]
impl<C: ConnectionTrait + Send + Sync> StaffRepository for SeaRepositories<C> {
    async fn all(&self, outlet: OutletId) -> Result<Vec<StaffMember>, RepoError> {
        staff::Entity::find()
            .filter(staff::Column::OutletId.eq(outlet.0))
            .order_by_asc(staff::Column::Id)
            .all(&self.0)
            .await
            .map_err(classify)?
            .into_iter()
            .map(member)
            .collect()
    }

    async fn find(&self, outlet: OutletId, id: StaffId) -> Result<Option<StaffMember>, RepoError> {
        staff::Entity::find_by_id(id.0)
            .filter(staff::Column::OutletId.eq(outlet.0))
            .one(&self.0)
            .await
            .map_err(classify)?
            .map(member)
            .transpose()
    }

    async fn insert(&self, outlet: OutletId, new: &StaffMember) -> Result<(), RepoError> {
        let row = staff::ActiveModel {
            id: Set(new.id.0),
            outlet_id: Set(outlet.0),
            name: Set(new.name.clone()),
            role: Set(new.role.as_str().into()),
            is_approver: Set(new.is_approver),
            pin_hash: Set(new.pin_hash.clone()),
            archived_at: Set(new.archived_at.map(to_ms)),
            version: Set(new.version),
        };
        staff::Entity::insert(row).exec_without_returning(&self.0).await.map_err(classify)?;
        Ok(())
    }

    async fn save(&self, changed: &StaffMember) -> Result<(), RepoError> {
        let row = staff::ActiveModel {
            name: Set(changed.name.clone()),
            role: Set(changed.role.as_str().into()),
            is_approver: Set(changed.is_approver),
            pin_hash: Set(changed.pin_hash.clone()),
            archived_at: Set(changed.archived_at.map(to_ms)),
            version: Set(changed.version + 1),
            ..Default::default()
        };
        let result = staff::Entity::update_many()
            .set(row)
            .filter(staff::Column::Id.eq(changed.id.0))
            .filter(staff::Column::Version.eq(changed.version))
            .exec(&self.0)
            .await
            .map_err(classify)?;
        if result.rows_affected == 1 { Ok(()) } else { Err(RepoError::VersionConflict) }
    }

    async fn pin_attempts(&self, device: DeviceId, who: StaffId) -> Result<PinAttempts, RepoError> {
        let row = pin_attempt::Entity::find_by_id((device.0, who.0))
            .one(&self.0)
            .await
            .map_err(classify)?;
        let Some(row) = row else { return Ok(PinAttempts::default()) };
        Ok(PinAttempts {
            failures: row.failures,
            locked_until: row.locked_until.map(from_ms).transpose()?,
            version: row.version,
        })
    }

    async fn save_pin_attempts(
        &self,
        device: DeviceId,
        who: StaffId,
        attempts: &PinAttempts,
    ) -> Result<(), RepoError> {
        let row = pin_attempt::ActiveModel {
            device_id: Set(device.0),
            staff_id: Set(who.0),
            failures: Set(attempts.failures),
            locked_until: Set(attempts.locked_until.map(to_ms)),
            version: Set(attempts.version + 1),
        };
        if attempts.version == 0 {
            let saved = pin_attempt::Entity::insert(row)
                .exec_without_returning(&self.0)
                .await
                .map_err(classify);
            return match saved {
                Ok(_) => Ok(()),
                Err(RepoError::Duplicate) => Err(RepoError::VersionConflict),
                Err(error) => Err(error),
            };
        }
        let result = pin_attempt::Entity::update_many()
            .set(row)
            .filter(pin_attempt::Column::DeviceId.eq(device.0))
            .filter(pin_attempt::Column::StaffId.eq(who.0))
            .filter(pin_attempt::Column::Version.eq(attempts.version))
            .exec(&self.0)
            .await
            .map_err(classify)?;
        if result.rows_affected == 1 { Ok(()) } else { Err(RepoError::VersionConflict) }
    }
}

fn device_from(row: device::Model) -> Result<Device, RepoError> {
    let signed_in = match (row.staff_id, row.signed_in_until) {
        (Some(who), Some(until)) => Some((StaffId(who), from_ms(until)?)),
        _ => None,
    };
    Ok(Device {
        id: DeviceId(row.id),
        name: row.name,
        token_hash: row.token_hash,
        registered_by: row.registered_by.map(StaffId),
        signed_in,
        last_used_at: from_ms(row.last_used_at)?,
        revoked_at: row.revoked_at.map(from_ms).transpose()?,
        created_at: from_ms(row.created_at)?,
    })
}

#[async_trait]
impl<C: ConnectionTrait + Send + Sync> DeviceRepository for SeaRepositories<C> {
    async fn all(&self, outlet: OutletId) -> Result<Vec<Device>, RepoError> {
        device::Entity::find()
            .filter(device::Column::OutletId.eq(outlet.0))
            .order_by_asc(device::Column::Id)
            .all(&self.0)
            .await
            .map_err(classify)?
            .into_iter()
            .map(device_from)
            .collect()
    }

    async fn by_token(
        &self,
        outlet: OutletId,
        token_hash: &str,
    ) -> Result<Option<Device>, RepoError> {
        device::Entity::find()
            .filter(device::Column::TokenHash.eq(token_hash))
            .filter(device::Column::OutletId.eq(outlet.0))
            .filter(device::Column::RevokedAt.is_null())
            .one(&self.0)
            .await
            .map_err(classify)?
            .map(device_from)
            .transpose()
    }

    async fn insert(&self, outlet: OutletId, new: &Device) -> Result<(), RepoError> {
        let row = device::ActiveModel {
            id: Set(new.id.0),
            outlet_id: Set(outlet.0),
            name: Set(new.name.clone()),
            token_hash: Set(new.token_hash.clone()),
            registered_by: Set(new.registered_by.map(|s| s.0)),
            staff_id: Set(new.signed_in.map(|(who, _)| who.0)),
            signed_in_until: Set(new.signed_in.map(|(_, until)| to_ms(until))),
            last_used_at: Set(to_ms(new.last_used_at)),
            revoked_at: Set(new.revoked_at.map(to_ms)),
            created_at: Set(to_ms(new.created_at)),
        };
        device::Entity::insert(row).exec_without_returning(&self.0).await.map_err(classify)?;
        Ok(())
    }

    async fn set_signed_in(
        &self,
        id: DeviceId,
        who: Option<(StaffId, DateTime<Utc>)>,
        now: DateTime<Utc>,
    ) -> Result<(), RepoError> {
        let row = device::ActiveModel {
            staff_id: Set(who.map(|(who, _)| who.0)),
            signed_in_until: Set(who.map(|(_, until)| to_ms(until))),
            last_used_at: Set(to_ms(now)),
            ..Default::default()
        };
        device::Entity::update_many()
            .set(row)
            .filter(device::Column::Id.eq(id.0))
            .exec(&self.0)
            .await
            .map_err(classify)?;
        Ok(())
    }

    async fn sign_out_everywhere(&self, outlet: OutletId, who: StaffId) -> Result<(), RepoError> {
        let row = device::ActiveModel {
            staff_id: Set(None),
            signed_in_until: Set(None),
            ..Default::default()
        };
        device::Entity::update_many()
            .set(row)
            .filter(device::Column::OutletId.eq(outlet.0))
            .filter(device::Column::StaffId.eq(who.0))
            .exec(&self.0)
            .await
            .map_err(classify)?;
        Ok(())
    }

    async fn revoke(
        &self,
        outlet: OutletId,
        id: DeviceId,
        at: DateTime<Utc>,
    ) -> Result<(), RepoError> {
        let row = device::ActiveModel {
            revoked_at: Set(Some(to_ms(at))),
            staff_id: Set(None),
            signed_in_until: Set(None),
            ..Default::default()
        };
        let result = device::Entity::update_many()
            .set(row)
            .filter(device::Column::Id.eq(id.0))
            .filter(device::Column::OutletId.eq(outlet.0))
            .filter(device::Column::RevokedAt.is_null())
            .exec(&self.0)
            .await
            .map_err(classify)?;
        if result.rows_affected == 1 { Ok(()) } else { Err(RepoError::NotFound) }
    }

    async fn add_code(
        &self,
        outlet: OutletId,
        code_hash: &str,
        created_by: Option<StaffId>,
        expires_at: DateTime<Utc>,
    ) -> Result<(), RepoError> {
        let row = device_code::ActiveModel {
            code_hash: Set(code_hash.into()),
            outlet_id: Set(outlet.0),
            created_by: Set(created_by.map(|s| s.0)),
            expires_at: Set(to_ms(expires_at)),
            used_at: Set(None),
        };
        device_code::Entity::insert(row).exec_without_returning(&self.0).await.map_err(classify)?;
        Ok(())
    }

    async fn take_code(
        &self,
        outlet: OutletId,
        code_hash: &str,
        now: DateTime<Utc>,
    ) -> Result<Option<StaffId>, RepoError> {
        // One guarded update, so two tablets can't both use a code.
        let row = device_code::ActiveModel { used_at: Set(Some(to_ms(now))), ..Default::default() };
        let result = device_code::Entity::update_many()
            .set(row)
            .filter(device_code::Column::CodeHash.eq(code_hash))
            .filter(device_code::Column::OutletId.eq(outlet.0))
            .filter(device_code::Column::UsedAt.is_null())
            .filter(device_code::Column::ExpiresAt.gt(to_ms(now)))
            .exec(&self.0)
            .await
            .map_err(classify)?;
        if result.rows_affected != 1 {
            return Err(RepoError::NotFound);
        }
        let used = device_code::Entity::find_by_id(code_hash.to_owned())
            .one(&self.0)
            .await
            .map_err(classify)?;
        Ok(used.and_then(|code| code.created_by).map(StaffId))
    }
}

#[async_trait]
impl<C: ConnectionTrait + Send + Sync> ApprovalRepository for SeaRepositories<C> {
    async fn insert(&self, outlet: OutletId, grant: &ApprovalGrant) -> Result<(), RepoError> {
        let row = approval_grant::ActiveModel {
            id: Set(grant.id.0),
            outlet_id: Set(outlet.0),
            action: Set(grant.action.as_str().into()),
            target_id: Set(grant.target),
            amount_sen: Set(grant.amount.sen()),
            requested_by: Set(grant.requested_by.0),
            approved_by: Set(grant.approved_by.0),
            expires_at: Set(to_ms(grant.expires_at)),
            used_at: Set(None),
        };
        approval_grant::Entity::insert(row)
            .exec_without_returning(&self.0)
            .await
            .map_err(classify)?;
        Ok(())
    }

    async fn take(
        &self,
        id: GrantId,
        action: ApprovalAction,
        target: Uuid,
        amount: MoneySen,
        requested_by: StaffId,
        now: DateTime<Utc>,
    ) -> Result<StaffId, RepoError> {
        let row =
            approval_grant::ActiveModel { used_at: Set(Some(to_ms(now))), ..Default::default() };
        let result = approval_grant::Entity::update_many()
            .set(row)
            .filter(approval_grant::Column::Id.eq(id.0))
            .filter(approval_grant::Column::Action.eq(action.as_str()))
            .filter(approval_grant::Column::TargetId.eq(target))
            .filter(approval_grant::Column::AmountSen.eq(amount.sen()))
            .filter(approval_grant::Column::RequestedBy.eq(requested_by.0))
            .filter(approval_grant::Column::UsedAt.is_null())
            .filter(approval_grant::Column::ExpiresAt.gt(to_ms(now)))
            .exec(&self.0)
            .await
            .map_err(classify)?;
        if result.rows_affected != 1 {
            return Err(RepoError::NotFound);
        }
        approval_grant::Entity::find_by_id(id.0)
            .one(&self.0)
            .await
            .map_err(classify)?
            .map(|row| StaffId(row.approved_by))
            .ok_or(RepoError::NotFound)
    }
}

#[async_trait]
impl<C: ConnectionTrait + Send + Sync> AuditLog for SeaRepositories<C> {
    async fn append(&self, outlet: OutletId, entry: &AuditEntry) -> Result<(), RepoError> {
        let row = audit_entry::ActiveModel {
            id: Set(entry.id),
            outlet_id: Set(outlet.0),
            actor_id: Set(entry.actor.map(|s| s.0)),
            approver_id: Set(entry.approver.map(|s| s.0)),
            device_id: Set(entry.device.map(|d| d.0)),
            action: Set(entry.action.as_str().into()),
            // Names have their own limits. This one only guards the column.
            target: Set(entry.target.chars().take(160).collect()),
            before_values: Set(entry.before.clone()),
            after_values: Set(entry.after.clone()),
            business_date: Set(entry.business_date.date()),
            created_at: Set(to_ms(entry.at)),
        };
        audit_entry::Entity::insert(row).exec_without_returning(&self.0).await.map_err(classify)?;
        Ok(())
    }

    async fn page(
        &self,
        outlet: OutletId,
        on: BusinessDate,
        before: Option<Uuid>,
        limit: u64,
    ) -> Result<Vec<AuditEntry>, RepoError> {
        let mut query = audit_entry::Entity::find()
            .filter(audit_entry::Column::OutletId.eq(outlet.0))
            .filter(audit_entry::Column::BusinessDate.eq(on.date()));
        if let Some(before) = before {
            query = query.filter(audit_entry::Column::Id.lt(before));
        }
        // IDs are made in time order, so they are also the order of events.
        query
            .order_by_desc(audit_entry::Column::Id)
            .limit(limit)
            .all(&self.0)
            .await
            .map_err(classify)?
            .into_iter()
            .map(|row| {
                Ok(AuditEntry {
                    id: row.id,
                    actor: row.actor_id.map(StaffId),
                    approver: row.approver_id.map(StaffId),
                    device: row.device_id.map(DeviceId),
                    action: parsed("audit_entries.action", &row.action)?,
                    target: row.target,
                    before: row.before_values,
                    after: row.after_values,
                    business_date: BusinessDate::from_date(row.business_date),
                    at: from_ms(row.created_at)?,
                })
            })
            .collect()
    }
}
