//! Devices, people, PINs and approvals.

use std::fmt::Write;

use chrono::{DateTime, Duration, Utc};
use domain::{
    Access, ApprovalAction, ApprovalGrant, AuditAction, Channel, Device, DeviceId, DomainError,
    DomainEvent, EventEnvelope, GrantId, MoneySen, Permission, Pin, PinAttempts, RepoError, Role,
    StaffId, StaffMember,
};
use rand::Rng;
use sha2::{Digest, Sha256};
use uuid::Uuid;

use crate::{App, AppError, Here, Transaction, UnitOfWork, app::event, audit::Changes, retry};

/// A one-way fingerprint for random values of 128 bits or more, and for codes
/// that stop working within the hour. Never for a PIN.
pub fn fingerprint(text: &str) -> String {
    Sha256::digest(text.as_bytes()).iter().fold(String::new(), |mut out, byte| {
        let _ = write!(out, "{byte:02x}");
        out
    })
}

/// Eight characters that are easy to read aloud: no 0, O, 1, I or L.
#[derive(Clone, Debug)]
pub struct DeviceCode(String);

impl DeviceCode {
    const LETTERS: &'static [u8] = b"23456789ABCDEFGHJKMNPQRSTUVWXYZ";
    /// From the admin screen, where the new device is close by.
    const SCREEN_MINUTES: i64 = 10;
    /// From `posctl`, during a first deployment.
    const SETUP_MINUTES: i64 = 60;

    pub(crate) fn random() -> Self {
        let mut rng = rand::rng();
        let pick = |_| char::from(Self::LETTERS[rng.random_range(0..Self::LETTERS.len())]);
        Self((0..8).map(pick).collect())
    }

    /// People add spaces and dashes, and forget capitals.
    pub(crate) fn typed(raw: &str) -> Self {
        Self(raw.chars().filter(char::is_ascii_alphanumeric).collect::<String>().to_uppercase())
    }

    pub(crate) fn plain(&self) -> &str {
        &self.0
    }

    /// Written as `ABCD-2345`.
    pub fn shown(&self) -> String {
        let (first, second) = self.0.split_at(4);
        format!("{first}-{second}")
    }
}

/// Someone signed in, and the device in their hands.
#[derive(Clone, Debug)]
pub struct Actor {
    pub staff: StaffMember,
    pub device: Device,
}

impl Actor {
    /// For things a role may do alone or not at all.
    pub fn must(&self, permission: Permission) -> Result<(), AppError> {
        match self.staff.access(permission) {
            Access::Yes => Ok(()),
            Access::WithApproval | Access::No => Err(AppError::NotAllowed),
        }
    }
}

/// What the staff screens show first.
pub struct Door {
    pub device: Option<Device>,
    pub actor: Option<Actor>,
    /// Who can sign in here. Empty on a device nobody registered, because the
    /// names are nobody else's business.
    pub people: Vec<StaffMember>,
    /// A new restaurant without an owner yet.
    pub needs_owner: bool,
}

pub struct NewDevice {
    pub code: String,
    pub name: String,
    pub token_hash: String,
    /// Only for the very first device: the owner's name and PIN.
    pub owner: Option<(String, Pin)>,
}

pub struct StaffDraft {
    pub name: String,
    pub role: Role,
    pub is_approver: bool,
}

pub struct ApprovalRequest {
    pub action: ApprovalAction,
    pub target: Uuid,
    pub amount: MoneySen,
    pub approver: StaffId,
    pub pin: Pin,
}

/// For `posctl setup-code`: the way in when no device is registered yet, or
/// when all of them are lost.
pub async fn setup_code(
    uow: &dyn UnitOfWork,
    outlet: domain::OutletId,
    now: DateTime<Utc>,
) -> Result<(DeviceCode, DateTime<Utc>), RepoError> {
    let code = DeviceCode::random();
    let until = now + Duration::minutes(DeviceCode::SETUP_MINUTES);
    let session = uow.session().await?;
    session.devices().add_code(outlet, &fingerprint(&code.0), None, until).await?;
    session.commit().await?;
    Ok((code, until))
}

impl App {
    /// Who is calling, from the value in the device's cookie.
    pub async fn actor(&self, here: &Here, token_hash: &str) -> Result<Option<Actor>, AppError> {
        let session = self.uow.session().await?;
        let Some(device) = session.devices().by_token(here.outlet.id, token_hash).await? else {
            return Ok(None);
        };
        let Some(id) = device.current_staff(here.now) else { return Ok(None) };
        let found = session.staff().find(here.outlet.id, id).await?;
        let staff = found.filter(|person| person.archived_at.is_none());
        Ok(staff.map(|staff| Actor { staff, device }))
    }

    pub async fn device(&self, here: &Here, token_hash: &str) -> Result<Option<Device>, AppError> {
        let session = self.uow.session().await?;
        Ok(session.devices().by_token(here.outlet.id, token_hash).await?)
    }

    pub async fn door(&self, here: &Here, token_hash: Option<&str>) -> Result<Door, AppError> {
        let session = self.uow.session().await?;
        let mut people = session.staff().all(here.outlet.id).await?;
        people.retain(|person| person.archived_at.is_none());
        let needs_owner = people.is_empty();
        let device = match token_hash {
            Some(hash) => session.devices().by_token(here.outlet.id, hash).await?,
            None => None,
        };
        let Some(device) = device else {
            return Ok(Door { device: None, actor: None, people: vec![], needs_owner });
        };
        let current = device.current_staff(here.now);
        let actor = people
            .iter()
            .find(|person| Some(person.id) == current)
            .map(|staff| Actor { staff: staff.clone(), device: device.clone() });
        Ok(Door { device: Some(device), actor, people, needs_owner })
    }

    pub async fn register_device(&self, here: &Here, new: NewDevice) -> Result<(), AppError> {
        let outlet = here.outlet.id;
        let name = Device::checked_name(&new.name)?;
        // Hashed before the transaction, because it is slow on purpose.
        let owner = match new.owner {
            Some((name, pin)) => {
                Some(StaffMember::new(&name, Role::Owner, false, self.pins.hash(&pin).await?)?)
            }
            None => None,
        };
        let code_hash = fingerprint(&DeviceCode::typed(&new.code).0);

        let tx = self.uow.begin().await?;
        let made_by = match tx.devices().take_code(outlet, &code_hash, here.now).await {
            Err(RepoError::NotFound) => return Err(AppError::WrongCode),
            other => other?,
        };
        let people = tx.staff().all(outlet).await?;
        let first = if people.iter().all(|person| person.archived_at.is_some()) {
            Some(owner.ok_or(DomainError::Required { field: "owner" })?)
        } else {
            // Someone is already in charge, so a code can't make another owner.
            None
        };
        let device = Device {
            id: DeviceId::generate(),
            name,
            token_hash: new.token_hash,
            registered_by: made_by,
            signed_in: first.as_ref().map(|o| (o.id, here.now + Device::SIGNED_IN_FOR)),
            last_used_at: here.now,
            revoked_at: None,
            created_at: here.now,
        };
        if let Some(owner) = &first {
            tx.staff().insert(outlet, owner).await?;
            let changes = Changes::none().with("role", owner.role.as_str());
            let entry = here.entry(None, AuditAction::StaffAdded, &owner.name, changes);
            tx.audit().append(outlet, &entry).await?;
        }
        tx.devices().insert(outlet, &device).await?;
        let mut entry =
            here.entry(None, AuditAction::DeviceRegistered, &device.name, Changes::none());
        entry.actor = made_by.or(first.map(|o| o.id));
        entry.device = Some(device.id);
        tx.audit().append(outlet, &entry).await?;
        Ok(self.commit(tx, vec![staff_changed(here, device.id.0)], here.now).await?)
    }

    pub async fn sign_in(
        &self,
        here: &Here,
        device: &Device,
        who: StaffId,
        pin: &Pin,
    ) -> Result<(), AppError> {
        let staff = self.check_pin(here, device.id, who, pin).await?;
        let tx = self.uow.begin().await?;
        let until = here.now + Device::SIGNED_IN_FOR;
        tx.devices().set_signed_in(device.id, Some((who, until)), here.now).await?;
        let actor = Actor { staff, device: device.clone() };
        let entry = here.entry(Some(&actor), AuditAction::SignedIn, &device.name, Changes::none());
        tx.audit().append(here.outlet.id, &entry).await?;
        Ok(tx.commit().await?)
    }

    /// Locks the screen. The device stays registered.
    pub async fn sign_out(&self, here: &Here, device: &Device) -> Result<(), AppError> {
        let session = self.uow.session().await?;
        session.devices().set_signed_in(device.id, None, here.now).await?;
        Ok(session.commit().await?)
    }

    /// Checks a PIN on a device, and locks that person there after five wrong
    /// ones in a row.
    pub(crate) async fn check_pin(
        &self,
        here: &Here,
        device: DeviceId,
        who: StaffId,
        pin: &Pin,
    ) -> Result<StaffMember, AppError> {
        let outlet = here.outlet.id;
        let session = self.uow.session().await?;
        let staff = session
            .staff()
            .find(outlet, who)
            .await?
            .filter(|person| person.archived_at.is_none())
            .ok_or(RepoError::NotFound)?;
        let before = session.staff().pin_attempts(device, who).await?;
        if before.is_locked(here.now) {
            return Err(AppError::PinLocked);
        }
        // Counted and saved first. Two guesses at once can't both be the
        // fourth: the second one finds another version, and is refused.
        let counted = before.with_try(here.now);
        match session.staff().save_pin_attempts(device, who, &counted).await {
            Err(RepoError::VersionConflict) => return Err(AppError::SlowDown),
            other => other?,
        }
        session.commit().await?;

        let is_right = self.pins.verify(pin, &staff.pin_hash).await;
        let session = self.uow.session().await?;
        if is_right {
            let saved = PinAttempts { version: before.version + 1, ..counted };
            // Another guess may have been counted meanwhile. It clears itself
            // or stays counted; either way this PIN was right.
            match session.staff().save_pin_attempts(device, who, &saved.cleared()).await {
                Ok(()) | Err(RepoError::VersionConflict) => {}
                Err(error) => return Err(error.into()),
            }
            session.commit().await?;
            return Ok(staff);
        }
        let locked = counted.is_locked(here.now);
        let action = if locked { AuditAction::PinLocked } else { AuditAction::PinFailed };
        let mut entry = here.entry(None, action, &staff.name, Changes::none());
        entry.device = Some(device);
        session.audit().append(outlet, &entry).await?;
        session.commit().await?;
        if locked {
            Err(AppError::PinLocked)
        } else {
            Err(AppError::WrongPin { tries_left: counted.tries_left() })
        }
    }

    /// A manager types their PIN on the device of the person asking.
    pub async fn approve(
        &self,
        here: &Here,
        actor: &Actor,
        request: ApprovalRequest,
    ) -> Result<GrantId, AppError> {
        let needs = match request.action {
            ApprovalAction::VoidRound => Permission::VoidConfirmed,
            ApprovalAction::Discount | ApprovalAction::Refund => Permission::GiveMoneyBack,
            ApprovalAction::CorrectCount => Permission::CorrectCashCount,
        };
        if actor.staff.access(needs) == Access::No {
            return Err(AppError::NotAllowed);
        }
        let approver =
            self.check_pin(here, actor.device.id, request.approver, &request.pin).await?;
        if !approver.is_manager() {
            return Err(AppError::NotAllowed);
        }
        let grant = ApprovalGrant {
            id: GrantId::generate(),
            action: request.action,
            target: request.target,
            amount: request.amount,
            requested_by: actor.staff.id,
            approved_by: approver.id,
            expires_at: here.now + ApprovalGrant::VALID_FOR,
        };
        let tx = self.uow.begin().await?;
        tx.approvals().insert(here.outlet.id, &grant).await?;
        let changes = Changes::none()
            .with("action", grant.action.as_str())
            .with("amount_sen", grant.amount.sen());
        let entry = here.entry(Some(actor), AuditAction::ApprovalGiven, &approver.name, changes);
        let entry = domain::AuditEntry { approver: Some(approver.id), ..entry };
        tx.audit().append(here.outlet.id, &entry).await?;
        tx.commit().await?;
        Ok(grant.id)
    }

    pub async fn change_own_pin(
        &self,
        here: &Here,
        actor: &Actor,
        old: &Pin,
        new: &Pin,
    ) -> Result<(), AppError> {
        let staff = self.check_pin(here, actor.device.id, actor.staff.id, old).await?;
        self.save_pin(here, actor, staff, new).await
    }

    async fn save_pin(
        &self,
        here: &Here,
        actor: &Actor,
        staff: StaffMember,
        new: &Pin,
    ) -> Result<(), AppError> {
        let changed = StaffMember { pin_hash: self.pins.hash(new).await?, ..staff };
        let tx = self.uow.begin().await?;
        tx.staff().save(&changed).await?;
        let entry =
            here.entry(Some(actor), AuditAction::PinChanged, &changed.name, Changes::none());
        tx.audit().append(here.outlet.id, &entry).await?;
        if changed.id != actor.staff.id {
            tx.devices().sign_out_everywhere(here.outlet.id, changed.id).await?;
        }
        Ok(self.commit(tx, vec![staff_changed(here, changed.id.0)], here.now).await?)
    }

    pub async fn people(&self, here: &Here, actor: &Actor) -> Result<Vec<StaffMember>, AppError> {
        actor.must(Permission::ManageOutlet)?;
        let session = self.uow.session().await?;
        Ok(session.staff().all(here.outlet.id).await?)
    }

    pub async fn add_person(
        &self,
        here: &Here,
        actor: &Actor,
        draft: StaffDraft,
        pin: &Pin,
    ) -> Result<StaffId, AppError> {
        actor.must(Permission::ManageOutlet)?;
        let hash = self.pins.hash(pin).await?;
        let new = StaffMember::new(&draft.name, draft.role, draft.is_approver, hash)?;
        let tx = self.uow.begin().await?;
        tx.staff().insert(here.outlet.id, &new).await?;
        let changes =
            Changes::none().with("role", new.role.as_str()).with("approver", new.is_approver);
        let entry = here.entry(Some(actor), AuditAction::StaffAdded, &new.name, changes);
        tx.audit().append(here.outlet.id, &entry).await?;
        self.commit(tx, vec![staff_changed(here, new.id.0)], here.now).await?;
        Ok(new.id)
    }

    pub async fn edit_person(
        &self,
        here: &Here,
        actor: &Actor,
        id: StaffId,
        seen: i32,
        draft: StaffDraft,
    ) -> Result<(), AppError> {
        actor.must(Permission::ManageOutlet)?;
        let name = StaffMember::checked_name(&draft.name)?;
        let tx = self.uow.begin().await?;
        let old = tx.staff().find(here.outlet.id, id).await?.ok_or(RepoError::NotFound)?;
        if old.version != seen {
            return Err(RepoError::VersionConflict.into());
        }
        let new =
            StaffMember { name, role: draft.role, is_approver: draft.is_approver, ..old.clone() };
        if new.role != Role::Owner {
            keep_an_owner(&tx.staff().all(here.outlet.id).await?, id)?;
        }
        tx.staff().save(&new).await?;
        let changes = Changes::none()
            .changed("name", &old.name, &new.name)
            .changed("role", old.role.as_str(), new.role.as_str())
            .changed("approver", old.is_approver, new.is_approver);
        let entry = here.entry(Some(actor), AuditAction::StaffEdited, &old.name, changes);
        tx.audit().append(here.outlet.id, &entry).await?;
        Ok(self.commit(tx, vec![staff_changed(here, id.0)], here.now).await?)
    }

    /// For someone who forgot theirs. It signs them out everywhere.
    pub async fn reset_pin(
        &self,
        here: &Here,
        actor: &Actor,
        id: StaffId,
        new: &Pin,
    ) -> Result<(), AppError> {
        actor.must(Permission::ManageOutlet)?;
        let session = self.uow.session().await?;
        let staff = session.staff().find(here.outlet.id, id).await?;
        let staff = staff.filter(|s| s.archived_at.is_none()).ok_or(RepoError::NotFound)?;
        self.save_pin(here, actor, staff, new).await
    }

    /// Hides them and signs them out. The log keeps their name.
    pub async fn remove_person(
        &self,
        here: &Here,
        actor: &Actor,
        id: StaffId,
    ) -> Result<(), AppError> {
        actor.must(Permission::ManageOutlet)?;
        let tx = self.uow.begin().await?;
        let people = tx.staff().all(here.outlet.id).await?;
        keep_an_owner(&people, id)?;
        let staff = people
            .into_iter()
            .find(|person| person.id == id && person.archived_at.is_none())
            .ok_or(RepoError::NotFound)?;
        let gone = StaffMember { archived_at: Some(here.now), ..staff };
        tx.staff().save(&gone).await?;
        tx.devices().sign_out_everywhere(here.outlet.id, id).await?;
        let entry = here.entry(Some(actor), AuditAction::StaffRemoved, &gone.name, Changes::none());
        tx.audit().append(here.outlet.id, &entry).await?;
        Ok(self.commit(tx, vec![staff_changed(here, id.0)], here.now).await?)
    }

    pub async fn devices(&self, here: &Here, actor: &Actor) -> Result<Vec<Device>, AppError> {
        actor.must(Permission::RegisterDevice)?;
        let session = self.uow.session().await?;
        let mut devices = session.devices().all(here.outlet.id).await?;
        devices.retain(|device| device.revoked_at.is_none());
        Ok(devices)
    }

    pub async fn device_code(
        &self,
        here: &Here,
        actor: &Actor,
    ) -> Result<(DeviceCode, DateTime<Utc>), AppError> {
        actor.must(Permission::RegisterDevice)?;
        let code = DeviceCode::random();
        let until = here.now + Duration::minutes(DeviceCode::SCREEN_MINUTES);
        let tx = self.uow.begin().await?;
        let made_by = Some(actor.staff.id);
        tx.devices().add_code(here.outlet.id, &fingerprint(&code.0), made_by, until).await?;
        let entry = here.entry(Some(actor), AuditAction::DeviceCodeMade, "", Changes::none());
        tx.audit().append(here.outlet.id, &entry).await?;
        tx.commit().await?;
        Ok((code, until))
    }

    pub async fn cancel_device(
        &self,
        here: &Here,
        actor: &Actor,
        id: DeviceId,
    ) -> Result<(), AppError> {
        actor.must(Permission::RegisterDevice)?;
        retry::on_busy(|| async {
            let tx = self.uow.begin().await?;
            let devices = tx.devices().all(here.outlet.id).await?;
            let device = devices.iter().find(|d| d.id == id).ok_or(RepoError::NotFound)?;
            tx.devices().revoke(here.outlet.id, id, here.now).await?;
            let entry = here.entry(
                Some(actor),
                AuditAction::DeviceCancelled,
                &device.name,
                Changes::none(),
            );
            tx.audit().append(here.outlet.id, &entry).await?;
            self.commit(tx, vec![staff_changed(here, id.0)], here.now).await
        })
        .await?;
        Ok(())
    }
}

/// Checks that this person may do it, or that a manager has just agreed to
/// exactly this: one action, on one thing, for one amount. Returns the manager,
/// unless the person asking is one.
pub(crate) async fn approved(
    tx: &dyn Transaction,
    here: &Here,
    actor: &Actor,
    needs: Permission,
    grant: Option<GrantId>,
    (action, target, amount): (ApprovalAction, Uuid, MoneySen),
) -> Result<Option<StaffId>, AppError> {
    match actor.staff.access(needs) {
        Access::Yes => return Ok(None),
        Access::No => return Err(AppError::NotAllowed),
        Access::WithApproval => {}
    }
    let Some(grant) = grant else { return Err(AppError::ApprovalNeeded { amount }) };
    match tx.approvals().take(grant, action, target, amount, actor.staff.id, here.now).await {
        Ok(approver) => Ok(Some(approver)),
        // Used, too old, or given for something else. Ask again.
        Err(RepoError::NotFound) => Err(AppError::ApprovalNeeded { amount }),
        Err(error) => Err(error.into()),
    }
}

/// Someone must always be able to open the settings.
fn keep_an_owner(people: &[StaffMember], leaving: StaffId) -> Result<(), DomainError> {
    let another =
        people.iter().any(|p| p.id != leaving && p.role == Role::Owner && p.archived_at.is_none());
    let is_owner = people.iter().any(|p| p.id == leaving && p.role == Role::Owner);
    if is_owner && !another { Err(DomainError::Invalid { field: "last_owner" }) } else { Ok(()) }
}

/// Tells the other staff screens to look again, so a cancelled device locks
/// itself within a second.
fn staff_changed(here: &Here, entity: Uuid) -> EventEnvelope {
    event(Channel::Counter, DomainEvent::StaffChanged, entity, 0, here.now)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn codes_are_easy_to_type() {
        let code = DeviceCode::random();
        assert_eq!(code.shown().len(), 9);
        let messy = format!(" {} ", code.shown().to_lowercase().replace('-', " - "));
        assert_eq!(DeviceCode::typed(&messy).0, code.0);
        assert!(!code.0.contains(['0', 'O', '1', 'I', 'L']));
    }

    #[test]
    fn the_last_owner_stays() {
        let person = |role| StaffMember::new("X", role, false, String::new()).unwrap();
        let (owner, cashier) = (person(Role::Owner), person(Role::Cashier));
        let people = [owner.clone(), cashier.clone()];
        assert!(keep_an_owner(&people, owner.id).is_err());
        assert!(keep_an_owner(&people, cashier.id).is_ok());
        assert!(keep_an_owner(&[owner.clone(), person(Role::Owner)], owner.id).is_ok());
    }
}
