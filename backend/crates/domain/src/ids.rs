use uuid::Uuid;

macro_rules! ids {
    ($($(#[$doc:meta])* $name:ident),+ $(,)?) => {$(
        $(#[$doc])*
        #[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
        pub struct $name(pub Uuid);

        impl $name {
            /// A new time-ordered ID.
            pub fn generate() -> Self {
                Self(Uuid::now_v7())
            }
        }
    )+};
}

ids!(
    OutletId, CategoryId, DishId, RoundId, LineId, PaymentId, StaffId, DeviceId, GrantId, ZoneId,
    TableId, SessionId, GuestId, RequestId, StationId, TicketId, GroupId, ChoiceId, BillId,
    RefundId, ShiftId, AgentId, PrinterId, JobId,
);
