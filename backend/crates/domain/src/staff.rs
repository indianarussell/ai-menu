use async_trait::async_trait;
use chrono::{DateTime, Duration, Utc};

use crate::{
    DeviceId, DomainError, GrantId, MoneySen, OutletId, RepoError, StaffId, menu::text_enum,
    text::required,
};

text_enum!(Role, "role" {
    Owner => "owner",
    Cashier => "cashier",
    Waiter => "waiter",
    Kitchen => "kitchen",
});

text_enum!(
    /// One row each of the table in section 3 of the requirements. A test reads
    /// that table and compares every cell.
    Permission, "permission" {
        PlaceRound => "place_round",
        AcceptRound => "accept_round",
        AdvanceRound => "advance_round",
        ServeRound => "serve_round",
        CancelNewRound => "cancel_new_round",
        VoidConfirmed => "void_confirmed",
        EditRound => "edit_round",
        SetRush => "set_rush",
        SetAvailability => "set_availability",
        SetBusyMode => "set_busy_mode",
        EditMenu => "edit_menu",
        ManageTables => "manage_tables",
        AnswerRequests => "answer_requests",
        RotateTableKey => "rotate_table_key",
        IssueBill => "issue_bill",
        TakePayment => "take_payment",
        GiveMoneyBack => "give_money_back",
        ManageShift => "manage_shift",
        CorrectCashCount => "correct_cash_count",
        ReprintTicket => "reprint_ticket",
        ReprintReceipt => "reprint_receipt",
        OpenDrawer => "open_drawer",
        RegisterDevice => "register_device",
        ManageOutlet => "manage_outlet",
    }
);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Access {
    Yes,
    /// Only with a manager's approval.
    WithApproval,
    No,
}

impl Role {
    pub const fn access(self, permission: Permission) -> Access {
        use Access::{No, WithApproval, Yes};
        use Permission as P;
        match (self, permission) {
            (Self::Owner, _) => Yes,
            (Self::Cashier | Self::Waiter, P::VoidConfirmed)
            | (Self::Cashier, P::GiveMoneyBack | P::CorrectCashCount | P::OpenDrawer) => {
                WithApproval
            }
            (
                Self::Cashier | Self::Waiter,
                P::PlaceRound
                | P::AcceptRound
                | P::ServeRound
                | P::CancelNewRound
                | P::EditRound
                | P::ManageTables
                | P::AnswerRequests,
            )
            | (_, P::SetRush | P::ReprintTicket)
            | (
                Self::Cashier | Self::Kitchen,
                P::AdvanceRound | P::SetAvailability | P::SetBusyMode,
            )
            | (Self::Cashier, P::IssueBill | P::TakePayment | P::ManageShift | P::ReprintReceipt) => {
                Yes
            }
            _ => No,
        }
    }
}

/// Six digits. Never printed, stored or logged; only its hash is kept.
#[derive(Clone, PartialEq, Eq)]
pub struct Pin(String);

impl Pin {
    pub fn new(raw: &str) -> Result<Self, DomainError> {
        let digits = raw.as_bytes();
        let invalid = DomainError::Invalid { field: "pin" };
        if digits.len() != 6 || !digits.iter().all(u8::is_ascii_digit) {
            return Err(invalid);
        }
        // 111111, 123456 and 654321 are the first ones anybody tries.
        let step =
            |by: i16| digits.windows(2).all(|pair| i16::from(pair[1]) - i16::from(pair[0]) == by);
        if step(0) || step(1) || step(-1) {
            return Err(DomainError::Invalid { field: "pin_too_easy" });
        }
        Ok(Self(raw.to_owned()))
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl std::fmt::Debug for Pin {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Pin(******)")
    }
}

#[derive(Clone, PartialEq, Eq)]
pub struct StaffMember {
    pub id: StaffId,
    pub name: String,
    pub role: Role,
    /// The owner trusts them to approve what others may not do alone.
    pub is_approver: bool,
    pub pin_hash: String,
    pub archived_at: Option<DateTime<Utc>>,
    pub version: i32,
}

impl std::fmt::Debug for StaffMember {
    /// Leaves the PIN hash out, so it can't reach a log.
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("StaffMember")
            .field("id", &self.id)
            .field("name", &self.name)
            .field("role", &self.role)
            .finish_non_exhaustive()
    }
}

impl StaffMember {
    pub fn new(
        name: &str,
        role: Role,
        is_approver: bool,
        pin_hash: String,
    ) -> Result<Self, DomainError> {
        Ok(Self {
            id: StaffId::generate(),
            name: Self::checked_name(name)?,
            role,
            is_approver,
            pin_hash,
            archived_at: None,
            version: 1,
        })
    }

    pub fn checked_name(name: &str) -> Result<String, DomainError> {
        required("staff_name", name, 80)
    }

    /// The owner, or anyone the owner marked as an approver.
    pub const fn is_manager(&self) -> bool {
        matches!(self.role, Role::Owner) || self.is_approver
    }

    /// A manager doing it themselves needs nobody else's approval.
    pub const fn access(&self, permission: Permission) -> Access {
        match self.role.access(permission) {
            Access::WithApproval if self.is_manager() => Access::Yes,
            other => other,
        }
    }
}

/// Wrong PINs in a row, for one person on one device. Other people can still
/// sign in there, and the person can still sign in elsewhere.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct PinAttempts {
    pub failures: i32,
    pub locked_until: Option<DateTime<Utc>>,
    /// 0 when nothing has been saved yet.
    pub version: i32,
}

impl PinAttempts {
    pub const LIMIT: i32 = 5;
    pub const LOCK: Duration = Duration::minutes(5);

    pub fn is_locked(&self, now: DateTime<Utc>) -> bool {
        self.locked_until.is_some_and(|until| until > now)
    }

    /// Counts a try **before** the PIN is checked, so many guesses sent at the
    /// same moment can't all get through. A right PIN clears it afterwards.
    #[must_use]
    pub fn with_try(&self, now: DateTime<Utc>) -> Self {
        // A lock that has run out starts a new row of five.
        let before = if self.locked_until.is_some() { 0 } else { self.failures };
        let failures = before + 1;
        let locked_until = (failures >= Self::LIMIT).then(|| now + Self::LOCK);
        Self { failures, locked_until, version: self.version }
    }

    #[must_use]
    pub fn cleared(&self) -> Self {
        Self { failures: 0, locked_until: None, version: self.version }
    }

    pub fn tries_left(&self) -> i32 {
        (Self::LIMIT - self.failures).max(0)
    }
}

/// A tablet, computer or phone the owner allowed to open the staff screens.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Device {
    pub id: DeviceId,
    pub name: String,
    /// Fingerprint of the random value in its cookie.
    pub token_hash: String,
    pub registered_by: Option<StaffId>,
    /// Who is using it now, and until when.
    pub signed_in: Option<(StaffId, DateTime<Utc>)>,
    pub last_used_at: DateTime<Utc>,
    pub revoked_at: Option<DateTime<Utc>>,
    pub created_at: DateTime<Utc>,
}

impl Device {
    /// Long enough for the longest shift.
    pub const SIGNED_IN_FOR: Duration = Duration::hours(16);

    pub fn checked_name(name: &str) -> Result<String, DomainError> {
        required("device_name", name, 80)
    }

    pub fn current_staff(&self, now: DateTime<Utc>) -> Option<StaffId> {
        self.signed_in.filter(|(_, until)| *until > now).map(|(staff, _)| staff)
    }
}

text_enum!(
    /// What a manager can approve.
    ApprovalAction, "approval_action" {
        VoidRound => "void_round",
        Discount => "discount",
        /// Money back, before or after a bill was settled.
        Refund => "refund",
        CorrectCount => "correct_count",
    }
);

/// One permission slip: one action, one thing, one amount, one use, 60 seconds.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ApprovalGrant {
    pub id: GrantId,
    pub action: ApprovalAction,
    pub target: uuid::Uuid,
    pub amount: MoneySen,
    pub requested_by: StaffId,
    pub approved_by: StaffId,
    pub expires_at: DateTime<Utc>,
}

impl ApprovalGrant {
    pub const VALID_FOR: Duration = Duration::seconds(60);
}

#[async_trait]
pub trait StaffRepository: Send + Sync {
    /// Everyone, archived people too, because the audit log needs their names.
    async fn all(&self, outlet: OutletId) -> Result<Vec<StaffMember>, RepoError>;
    async fn find(&self, outlet: OutletId, id: StaffId) -> Result<Option<StaffMember>, RepoError>;
    async fn insert(&self, outlet: OutletId, new: &StaffMember) -> Result<(), RepoError>;
    async fn save(&self, changed: &StaffMember) -> Result<(), RepoError>;

    async fn pin_attempts(
        &self,
        device: DeviceId,
        staff: StaffId,
    ) -> Result<PinAttempts, RepoError>;
    /// `VersionConflict` when another try was counted in between.
    async fn save_pin_attempts(
        &self,
        device: DeviceId,
        staff: StaffId,
        attempts: &PinAttempts,
    ) -> Result<(), RepoError>;
}

#[async_trait]
pub trait DeviceRepository: Send + Sync {
    async fn all(&self, outlet: OutletId) -> Result<Vec<Device>, RepoError>;
    /// Never returns a cancelled device.
    async fn by_token(
        &self,
        outlet: OutletId,
        token_hash: &str,
    ) -> Result<Option<Device>, RepoError>;
    async fn insert(&self, outlet: OutletId, new: &Device) -> Result<(), RepoError>;
    async fn set_signed_in(
        &self,
        id: DeviceId,
        who: Option<(StaffId, DateTime<Utc>)>,
        now: DateTime<Utc>,
    ) -> Result<(), RepoError>;
    /// Signs a person out everywhere, after a new PIN or when they leave.
    async fn sign_out_everywhere(&self, outlet: OutletId, staff: StaffId) -> Result<(), RepoError>;
    async fn revoke(
        &self,
        outlet: OutletId,
        id: DeviceId,
        at: DateTime<Utc>,
    ) -> Result<(), RepoError>;

    async fn add_code(
        &self,
        outlet: OutletId,
        code_hash: &str,
        created_by: Option<StaffId>,
        expires_at: DateTime<Utc>,
    ) -> Result<(), RepoError>;
    /// Uses up a code. Returns who made it, or `NotFound` when it is wrong,
    /// old or used already.
    async fn take_code(
        &self,
        outlet: OutletId,
        code_hash: &str,
        now: DateTime<Utc>,
    ) -> Result<Option<StaffId>, RepoError>;
}

#[async_trait]
pub trait ApprovalRepository: Send + Sync {
    async fn insert(&self, outlet: OutletId, grant: &ApprovalGrant) -> Result<(), RepoError>;
    /// Uses the grant once. `NotFound` unless every detail matches. Returns
    /// who approved.
    async fn take(
        &self,
        id: GrantId,
        action: ApprovalAction,
        target: uuid::Uuid,
        amount: MoneySen,
        requested_by: StaffId,
        now: DateTime<Utc>,
    ) -> Result<StaffId, RepoError>;
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Reads the table people agreed on and checks every cell against the code.
    #[test]
    fn the_code_matches_the_permission_table_in_the_requirements() {
        let requirements = include_str!("../../../../docs/01-FRS.md");
        let rows: Vec<Vec<&str>> = requirements
            .lines()
            .skip_while(|line| !line.starts_with("| Action | Owner"))
            .skip(2)
            .take_while(|line| line.starts_with('|'))
            .map(|line| line.trim_matches('|').split(" | ").map(str::trim).collect())
            .collect();
        let find = |action: &str| {
            rows.iter()
                .find(|row| row[0].starts_with(action))
                .unwrap_or_else(|| panic!("the requirements have no row starting \"{action}\""))
        };
        use Permission as P;
        let named = [
            ("Place a round", P::PlaceRound),
            ("Accept a round", P::AcceptRound),
            ("Advance to", P::AdvanceRound),
            ("Mark served", P::ServeRound),
            ("Cancel a `New`", P::CancelNewRound),
            ("Void after", P::VoidConfirmed),
            ("Edit a round", P::EditRound),
            ("Set or clear Rush", P::SetRush),
            ("Toggle sold out", P::SetAvailability),
            ("Set busy mode", P::SetBusyMode),
            ("Edit menu", P::EditMenu),
            ("Open a table", P::ManageTables),
            ("Acknowledge", P::AnswerRequests),
            ("Rotate a table", P::RotateTableKey),
            ("Issue or reopen", P::IssueBill),
            ("Take payment", P::TakePayment),
            ("Discount, refund", P::GiveMoneyBack),
            ("Open or close a shift", P::ManageShift),
            ("Correct a closed", P::CorrectCashCount),
            ("Print a kitchen ticket", P::ReprintTicket),
            ("Print a receipt", P::ReprintReceipt),
            ("Open the drawer", P::OpenDrawer),
            ("Register a device", P::RegisterDevice),
            ("Settings, staff", P::ManageOutlet),
        ];
        assert_eq!(named.len(), Permission::ALL.len());
        // One more row says when accepting also starts the cooking.
        assert_eq!(rows.len(), named.len() + 1, "a row was added to the table but not here");
        for (action, permission) in named {
            let row = find(action);
            for (role, cell) in Role::ALL.iter().zip(&row[1..]) {
                let expected = match *cell {
                    "✓" => Access::Yes,
                    "PIN" => Access::WithApproval,
                    "–" => Access::No,
                    other => panic!("unknown mark {other} for {action}"),
                };
                assert_eq!(role.access(permission), expected, "{action}, {}", role.as_str());
            }
        }
    }

    #[test]
    fn an_approver_needs_nobody_else() {
        let mut ben = StaffMember::new("Ben", Role::Cashier, false, String::new()).unwrap();
        assert_eq!(ben.access(Permission::VoidConfirmed), Access::WithApproval);
        ben.is_approver = true;
        assert_eq!(ben.access(Permission::VoidConfirmed), Access::Yes);
        assert_eq!(ben.access(Permission::EditMenu), Access::No, "approving is not owning");
    }

    #[test]
    fn a_pin_is_six_digits_and_not_the_obvious_ones() {
        for good in ["480213", "112233", "000001"] {
            assert!(Pin::new(good).is_ok(), "{good}");
        }
        for bad in ["", "12345", "1234567", "12a456", "１２３４５６", "111111", "123456", "987654"]
        {
            assert!(Pin::new(bad).is_err(), "{bad}");
        }
        assert_eq!(format!("{:?}", Pin::new("480213").unwrap()), "Pin(******)");
    }

    #[test]
    fn the_fifth_wrong_pin_locks_for_five_minutes() {
        let now = DateTime::from_timestamp(1_800_000_000, 0).unwrap();
        let mut attempts = PinAttempts::default();
        for left in [4, 3, 2, 1] {
            attempts = attempts.with_try(now);
            assert_eq!((attempts.tries_left(), attempts.is_locked(now)), (left, false));
        }
        attempts = attempts.with_try(now);
        assert!(attempts.is_locked(now + Duration::seconds(299)));
        assert!(!attempts.is_locked(now + Duration::seconds(300)));
        // Afterwards the count starts again, instead of locking on the next slip.
        let later = attempts.with_try(now + Duration::minutes(6));
        assert_eq!((later.failures, later.locked_until), (1, None));
        assert_eq!(attempts.cleared().failures, 0);
    }
}
