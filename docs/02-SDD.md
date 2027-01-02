# System Design: Kopi & Hearth POS

For developers. Requirements are in [01-FRS.md](01-FRS.md) and are referred to here by ID. Setup steps are in [03-DEVELOPER-SETUP-GUIDE.md](03-DEVELOPER-SETUP-GUIDE.md).

Status: R1 in full detail, R2 and R3 as extension points only. Steps B0 to B5 are built (1 January 2027); section 10 holds their measurements.

## 1. Glossary

The same word is used in Rust, table names, TypeScript and the interface.

| Term | Meaning | Table |
|---|---|---|
| `TableSession` (`Visit` in Rust, where "session" already means a database connection) | One party's visit, from the first scan to settling the bill. Covers one table, several after a merge, or none for takeaway | `table_sessions`, `session_tables` |
| `Guest` | One phone in a session | `guests` |
| `Basket`, `BasketLine` | What a session is about to order. Shared by its guests | `basket_lines` |
| `OrderRound` | One batch sent to the kitchen. A session has many | `order_rounds` |
| `OrderLineItem` | A dish in a round, with name, price, choices and tax class copied at order time | `order_line_items` |
| `KitchenTicket` | The part of one round that one station cooks | `kitchen_tickets` |
| `VoidReason` | Why a round or line was cancelled or voided | columns on both |
| Running total | A live estimate, worked out on request and never stored | – |
| `Bill`, `BillLine` | The issued, frozen amounts | `bills` |
| `Part` | One payable part of a bill. An undivided bill has one | in `bills` |
| `Payment`, `Refund` | Money in, money out. A payment never changes, apart from being voided | `payments`, `refunds` |
| `Shift` | One cash drawer's open period, with its `ZReport` | `shifts`, `cash_movements`, `shift_corrections` |
| `ApprovalGrant` | A manager's single-use permission | `approval_grants` |
| `BusinessDate` | The trading day in the outlet's timezone, ending at `day_end_hour` | column on most tables |

## 2. Strategic design

| Subdomain | Kind | Why |
|---|---|---|
| Orders, Tables, Kitchen | Core | The shared table, rounds and tickets are what the product is |
| Billing | Core | Wrong sen lose trust at once |
| Menu, Shifts, AI Waiter | Supporting | Needed, tuned to this market |
| Staff, Printing, Files, Weather | Generic | Standard problems with standard answers |

Each context is a module in `domain`, `application` and `infra`. Contexts hold each other's IDs, never each other's types.

```mermaid
flowchart LR
  subgraph Core
    T[Tables]
    O[Orders]
    K[Kitchen]
    B[Billing]
  end
  M[Menu] -- "price and tax snapshot" --> O
  T -- "SessionMoved, SessionsMerged" --> O
  O -- "RoundConfirmed" --> K
  K -- "TicketReady" --> O
  O -- "RoundServed, LineVoided" --> B
  B -- "BillSettled" --> O
  B -- "BillSettled" --> T
  B -- "CashTaken" --> S[Shifts]
  A[AI Waiter] -- "validated basket edits" --> T
  A -. "anti-corruption: AiModel port" .-> G[(Gemini)]
  B -. "anti-corruption: EInvoice port, R3" .-> I[(MyInvois)]
  K -. "print-protocol" .-> P[(Print agent)]
  B -. "print-protocol" .-> P
```

**Anti-corruption layers.** `AiModel` turns Gemini's tool calls into our own `ProposedEdit` values and drops anything it can't. `EInvoice` will turn a settled bill into LHDN's format without letting LHDN field names into `Billing`. `print-protocol` is a versioned ticket format, so an agent never sees domain types.

**Why a kitchen line and a bill line are different models.** They change for different reasons and at different times. A kitchen line cares about station, choices, notes and progress; it has no price, and it is finished within minutes. A bill line cares about amount, discount share and tax class; it has no notes, and must stay the same for years. One dish can be one bill line and two kitchen lines (a combo with a drink), or two bill lines and one kitchen line (split between two people). One shared model would let a kitchen edit move money.

## 3. Tactical design

### 3.1 Aggregates

| Aggregate | Always true |
|---|---|
| `TableSession` | A table has at most one open session. A closed or merged session accepts nothing. A guest edits only their own lines. A basket line can be sent once. |
| `Order` (one `OrderRound` with its lines and tickets) | Only the transitions in 3.2 happen. Lines keep their snapshot. Ready only when every ticket that isn't cancelled is Ready. Completed only when served **and** settled. |
| `Bill` | Lines and rates freeze when issued. Parts add up to the total. Payments never exceed what is due, apart from cash change. Settled exactly once. |
| `Shift` | One open shift per drawer. The expected amount stays hidden until a count is submitted. A closed shift never changes; a correction is a new record. |

`Menu` items and `Outlet` are simple versioned records. Portions and order numbers sit outside the aggregates, because many orders change them at the same moment (5.4).

### 3.2 States

Who may trigger each round state is in [FR-ORD-05](01-FRS.md#44-ordering-fr-ord).

```mermaid
stateDiagram-v2
  direction LR
  [*] --> New: send
  New --> Confirmed: accept
  New --> Cancelled: cancel with reason
  Confirmed --> Preparing: kitchen starts, or at once without a kitchen screen
  Confirmed --> Cancelled: void with approval
  Preparing --> Ready: last ticket ready
  Preparing --> Cancelled: void with approval
  Ready --> Served: mark served
  Ready --> Cancelled: void with approval
  Served --> Completed: bill settled
  Served --> Cancelled: void with approval
  Completed --> [*]
  Cancelled --> [*]
```

If the bill was settled first, `serve` moves the round through Served to Completed in one transaction. A settled round can't be voided; that is a refund.

```mermaid
stateDiagram-v2
  direction LR
  state "Table session" as TS {
    [*] --> Open
    Open --> BillRequested: ask for bill
    BillRequested --> Open: new round
    Open --> Closed: settled and served
    BillRequested --> Closed: settled and served
    Open --> Merged: merged into another
    BillRequested --> Merged: merged into another
  }
```

```mermaid
stateDiagram-v2
  direction LR
  state "Bill" as BL {
    [*] --> Issued
    Issued --> Issued: part payment, or one taken back
    Issued --> Reopened: taken back, no payment yet
    Reopened --> [*]: a new bill replaces it
    Issued --> Settled: last payment
  }
  state "Cashier shift" as SH {
    [*] --> Opened: float counted
    Opened --> Counted: blind count submitted
    Counted --> ShiftClosed: Z-report stored
  }
```

A table's status is worked out, not stored twice: Occupied or BillRequested comes from its open session, and only Vacant, Reserved and Cleaning are saved on the table.

### 3.3 Rust signatures

`MoneySen`, `BusinessDate`, `Channel`, `EventEnvelope`, `UnitOfWork` and `EventBus` exist already in [`crates/domain`](../backend/crates/domain/src) and [`crates/application/src/ports.rs`](../backend/crates/application/src/ports.rs). B1 built its part under these names: `OrderRound` (accept, advance, cancel, edit) in `order.rs`, `PricingPolicy::total` in `pricing.rs`, `RoundRepository` and `MenuRepository`. B3 built its part in `table.rs`, with other names: `Visit` for `TableSession`, `Visit::absorb` for `TableMergeService`, `VisitRepository` for `SessionRepository`. B5 built its part as `PricingPolicy::price` in `pricing.rs` (for `PricingAndTaxEngine`), `Bill` with `issue`, `split`, `take`, `take_back` and `refund` in `bill.rs` (for `BillSplitCalculator` too), `MoneySen::to_five_sen` (for `FiveSenRounding`), `Shift` and `ZReport` in `shift.rs`, and `SalesReport` in `report.rs`. The block below is the original plan, kept to show where each idea started.

```rust
use domain::{BusinessDate, DomainError, MoneySen, OutletId, RepoError};
use async_trait::async_trait;
use chrono::{DateTime, Utc};
use uuid::Uuid;

macro_rules! ids { ($($name:ident),+) => {$(
    #[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)] pub struct $name(pub Uuid);
)+}; }
ids!(SessionId, TableId, GuestId, RoundId, LineId, BillId, SplitId, PaymentId, ShiftId, StaffId, TicketId, DishId, ModifierId);

/// Hundredths of a percent: 6% is 600.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct BasisPoints(pub u32);

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum TaxClass { Fnb, AlcoholTobacco, None }

/// One dated row of tax settings.
#[derive(Clone, Copy, Debug)]
pub struct TaxRule { pub class: TaxClass, pub rate: BasisPoints, pub effective_from: BusinessDate }

impl TaxRule {
    /// The rule in force on a date, if any.
    pub fn in_force(rules: &[TaxRule], class: TaxClass, on: BusinessDate) -> Option<&TaxRule>;
}

/// Only built by `for_cash_due`, so nothing else can round a line or a tax.
#[derive(Clone, Copy, Debug)]
pub struct FiveSenRounding { due: MoneySen, adjustment: MoneySen }

impl FiveSenRounding {
    /// Endings 1, 2, 6, 7 go down; 3, 4, 8, 9 go up.
    pub fn for_cash_due(exact: MoneySen) -> Self;
    pub fn due(&self) -> MoneySen;
    pub fn adjustment(&self) -> MoneySen;
}

/// 256 random bits, sent once in a cookie. Only the hash is stored.
pub struct TableSessionToken([u8; 32]);
pub struct TokenHash(pub [u8; 32]);

impl TableSessionToken {
    pub fn from_random(bytes: [u8; 32]) -> Self;
    pub fn hash(&self) -> TokenHash;
}

/// A choice copied onto a line when it is ordered.
#[derive(Clone, Debug)]
pub struct SelectedModifier { pub id: ModifierId, pub name: String, pub price: MoneySen }

pub struct PricedLine {
    pub line: LineId,
    pub unit_price: MoneySen,
    pub modifiers: Vec<SelectedModifier>,
    pub quantity: u32,
    pub discount: MoneySen,
    pub tax_class: TaxClass,
}

pub struct PricingPolicy {
    /// Empty when there is no SST number (FR-BILL-03).
    pub tax: Vec<TaxRule>,
    pub service_charge: Option<BasisPoints>,
    pub prices_include_tax: bool,
}

pub struct TaxLine { pub class: TaxClass, pub rate: BasisPoints, pub amount: MoneySen }

pub struct BillTotals {
    pub discount: MoneySen,
    pub net: MoneySen,
    pub service_charge: MoneySen,
    pub tax: Vec<TaxLine>,
    pub total: MoneySen,
}

pub struct PricingAndTaxEngine<'a> { policy: &'a PricingPolicy }

impl<'a> PricingAndTaxEngine<'a> {
    pub fn new(policy: &'a PricingPolicy) -> Self;
    /// The calculation order of FR-BILL-01. Pure: the same input gives the same sen.
    pub fn total(&self, lines: &[PricedLine], bill_discount: MoneySen, on: BusinessDate) -> Result<BillTotals, DomainError>;
}

pub enum SplitPlan { Equally(u32), ByGuest(Vec<(GuestId, Vec<LineId>)>), ByLine(Vec<Vec<LineId>>) }

pub struct BillSplitCalculator;

impl BillSplitCalculator {
    /// Shares the final total by largest remainder, so parts always add up.
    pub fn split(totals: &BillTotals, lines: &[PricedLine], plan: &SplitPlan) -> Result<Vec<MoneySen>, DomainError>;
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RoundStatus { New, Confirmed, Preparing, Ready, Served, Completed, Cancelled }

impl RoundStatus {
    pub fn can_become(self, next: RoundStatus) -> bool;
}

pub struct VoidReason(String);

impl VoidReason {
    pub fn new(raw: &str) -> Result<Self, DomainError>;
}

/// What each aggregate's module owns. Fields stay private; methods return events.
pub struct TableSession { pub id: SessionId, pub version: i32, basket_version: i32 }
pub struct Order { pub id: RoundId, pub version: i32, status: RoundStatus, settled: bool }
pub struct Bill { pub id: BillId, pub version: i32, totals: BillTotals }
pub struct CashierShift { pub id: ShiftId, pub version: i32, float: MoneySen }

impl Order {
    pub fn accept(&mut self, kitchen_uses_screen: bool) -> Result<Vec<DomainEvent>, DomainError>;
    pub fn serve(&mut self) -> Result<Vec<DomainEvent>, DomainError>;
    pub fn settle(&mut self) -> Result<Vec<DomainEvent>, DomainError>;
    pub fn void(&mut self, reason: VoidReason) -> Result<Vec<DomainEvent>, DomainError>;
}

pub struct TableMergeService;

impl TableMergeService {
    /// Moves tables, guests, basket and rounds into `into`. Refused once either
    /// session has a payment.
    pub fn merge(into: &mut TableSession, from: &mut TableSession, any_payment: bool) -> Result<Vec<DomainEvent>, DomainError>;
}

/// Grows with each step. Events carry IDs and versions, never changed data.
#[derive(Clone, Debug)]
pub enum DomainEvent {
    SessionOpened { session: SessionId },
    SessionMoved { session: SessionId, to: TableId },
    SessionsMerged { into: SessionId, from: SessionId },
    SessionClosed { session: SessionId },
    BasketChanged { session: SessionId },
    ServiceRequested { session: SessionId },
    RoundSent { round: RoundId, session: SessionId },
    RoundChanged { round: RoundId, session: SessionId, status: RoundStatus },
    ServiceChanged,
    BillIssued { bill: BillId, session: SessionId },
    BillSettled { bill: BillId, session: SessionId },
    CashTaken { payment: PaymentId, shift: ShiftId, amount: MoneySen },
    MenuChanged { menu_version: i64 },
    AvailabilityChanged { dish: DishId, menu_version: i64 },
    ShiftOpened { shift: ShiftId },
    ShiftClosed { shift: ShiftId },
}

#[async_trait]
pub trait SessionRepository: Send + Sync {
    async fn open_for_table(&self, table: TableId) -> Result<Option<TableSession>, RepoError>;
    async fn by_token(&self, hash: &TokenHash) -> Result<Option<(TableSession, GuestId)>, RepoError>;
    async fn insert(&self, session: &TableSession, table: Option<TableId>) -> Result<(), RepoError>;
    async fn save(&self, session: &TableSession) -> Result<(), RepoError>;
}

#[async_trait]
pub trait OrderRepository: Send + Sync {
    async fn find(&self, id: RoundId) -> Result<Option<Order>, RepoError>;
    async fn by_session(&self, session: SessionId) -> Result<Vec<Order>, RepoError>;
    async fn board(&self, outlet: OutletId, on: BusinessDate) -> Result<Vec<Order>, RepoError>;
    async fn insert(&self, order: &Order) -> Result<(), RepoError>;
    async fn save(&self, order: &Order) -> Result<(), RepoError>;
}

#[async_trait]
pub trait KitchenRepository: Send + Sync {
    async fn stations(&self, outlet: OutletId) -> Result<Vec<Station>, RepoError>;
    async fn open_tickets(&self, outlet: OutletId, since: DateTime<Utc>) -> Result<Vec<Ticket>, RepoError>;
    async fn tickets_of(&self, rounds: &[RoundId]) -> Result<Vec<Ticket>, RepoError>;
    async fn put_tickets(&self, outlet: OutletId, tickets: &[Ticket]) -> Result<(), RepoError>;
    // … and adding, changing and removing stations.
}

#[async_trait]
pub trait BillRepository: Send + Sync {
    async fn find(&self, id: BillId) -> Result<Option<Bill>, RepoError>;
    async fn save(&self, bill: &Bill) -> Result<(), RepoError>;
}

#[async_trait]
pub trait ShiftRepository: Send + Sync {
    async fn open_for_drawer(&self, drawer: Uuid) -> Result<Option<CashierShift>, RepoError>;
    async fn save(&self, shift: &CashierShift) -> Result<(), RepoError>;
}

pub struct AuditEntry {
    pub id: Uuid, pub actor: Option<StaffId>, pub approver: Option<StaffId>,
    pub device: Option<DeviceId>, pub action: AuditAction, pub target: String,
    pub before: Option<String>, pub after: Option<String>,
    pub business_date: BusinessDate, pub at: DateTime<Utc>,
}

/// Append and read only. There is no update or delete to call.
#[async_trait]
pub trait AuditLog: Send + Sync {
    async fn append(&self, outlet: OutletId, entry: &AuditEntry) -> Result<(), RepoError>;
    async fn page(&self, outlet: OutletId, on: BusinessDate, before: Option<Uuid>, limit: u64)
        -> Result<Vec<AuditEntry>, RepoError>;
}
```

## 4. Ports, adapters and flows

```mermaid
flowchart LR
  V["api/index.rs (Vercel)"] --> R
  S["crates/server (local, container)"] --> R
  R["api: routes, types, live streams"] --> C["application: commands, queries, permissions"]
  C --> D["domain: rules"]
  C -- UnitOfWork --> DB[("PostgreSQL, MySQL or SQLite")]
  C -- EventBus --> E["memory or Redis"]
  C -- SharedStore --> E
  C -- FileStorage --> F["local folder or S3-compatible"]
  C -- AiModel --> G["Gemini, then built-in rules"]
  C -- WeatherSource --> W["Open-Meteo"]
```

| Port | Local adapter | Deployed adapter | Step |
|---|---|---|---|
| `UnitOfWork` | SeaORM | SeaORM | B0, built |
| `EventBus` | `MemoryBus` | `RedisBus` | B0, built |
| `AiModel` | Built-in rules | Gemini, falling back to the rules after 8 s | B1, built |
| `WeatherSource` | Open-Meteo, cached 15 min | The same, cached in Redis | B1, built |
| `FileStorage` | Folder | S3-compatible, uploaded straight from the browser | B1, built |
| `SharedStore`: counts for limits, and short-lived copies | Memory | Redis | B1, built. B2 adds the limits on guest changes |
| `PaymentGateway`, `EInvoice`, `DeliveryChannel` | – | One adapter per provider | R2, R3 |

### 4.1 One write request

```mermaid
sequenceDiagram
  participant P as Phone
  participant A as api
  participant C as application
  participant DB as Database
  participant R as Redis
  P->>A: POST /api/guest/rounds, Idempotency-Key
  A->>A: session from cookie, check the request's shape
  A->>C: SendBasket
  C->>DB: BEGIN
  C->>DB: claim the idempotency key
  C->>DB: load session, basket, dishes
  C->>C: domain checks and prices
  C->>DB: take portions, next order number
  C->>DB: round, lines, outbox rows, session version + 1
  C->>DB: COMMIT
  C->>R: publish the new events
  C->>DB: mark them sent, and resend up to 5 older ones
  A-->>P: 201 with the round
```

The reply waits for the publish, because on Vercel nothing may run after it. If Redis is down the order is still saved, and the outbox sends the event later.

**Idempotency.** The key is unique per phone (per session from B3). The row stores the ID of the order it made, so a repeat returns that order as it is now. A repeat with a different body is 422. One order takes 24 SQL statements and one basket change 16. A test fails above 30 and 19.

**One table at a time.** Two phones, a cashier and a waiter may change one table at the same moment. Every change starts its transaction with the same statement, and reads only after it:

```text
UPDATE table_sessions SET version = version + 1 WHERE id = ? AND status is open or bill_requested
```

The row lock makes the others wait their turn, so nobody works with an old basket, and nobody has to retry. The order matters on MySQL: there a transaction keeps showing what it saw at its first read, so reading before the lock would show the basket as it was before the wait. When two tables merge, both are locked, the smaller ID first.

**A diner sends while the cashier merges.** The order waits for the lock and then finds the table merged. It looks its guest up again, who now belongs to the other table, and runs once more there. A guest and their table are read in two statements, so a merge in between can make a phone look as if its table had closed. The lookup therefore starts again when it meets a merged table.

**Two stations tap at once.** An order is Ready when its last ticket is. Two stations that finish in the same moment would each see the other as unfinished. So every tap first locks the round in the same way, with `UPDATE order_rounds SET version = version + 1`, and only then reads its tickets.

**Tickets follow the order.** `Ticket::follow` compares what each station has with what the order now asks for: it makes new tickets, marks changed lines, crosses out what is gone and cancels a ticket with nothing left. Accepting, editing, cancelling, merging and splitting all go through this one function, so the kitchen can't drift from the order. Tickets are made with the kitchen screen off too, already out of sight, so that it can be switched on in the middle of a day.

**Two phones send at once.** Each request names the lines it was showing. The second finds them gone and gets 409 `basket_already_sent`. A line that a friend adds in the same moment isn't in the list, so it stays in the basket.

**Money takes its locks in one order:** the visit, the bill, the shift, then the orders. Each lock is the same kind of `UPDATE … version + 1`, done before anything is read. So two cashiers wait for each other and can't deadlock, and the one who comes second sees what the first one did. Changes to an order lock the visit first as well. That is why serving the last dish and paying for it in the same moment always ends with a completed order and a free table, whichever is first.

**A payment is taken once.** It carries an `Idempotency-Key`, and the bill's version as the cashier saw it. The same key again returns the same bill. Another cashier's version is old by then, so they get "already paid", or are shown the new amount.

**A count closes the door.** Every payment locks the open shift. The count locks it too, adds everything up in the same transaction and saves the Z-report with it, so a payment is either in the report or refused. The expected cash isn't in any reply before the count; the open shift says only how many payments there were.

**Taps on a poor connection.** The phone shows a change at once and keeps it, also after a refresh, until the server has it. Changes go one after another, each with the final quantity, so sending one again does no harm.

### 4.2 Live updates

```mermaid
sequenceDiagram
  participant B as Browser
  participant I as Instance 2
  participant R as Redis
  participant J as Instance 1
  B->>I: GET /api/events (cookie)
  I->>I: choose channels from the cookie
  I->>R: subscribe, once per instance
  I-->>B: hello
  B->>B: refetch everything on screen
  J->>R: publish RoundSent
  R-->>I: RoundSent
  I-->>B: update {event, entityId, entityVersion}
  B->>B: invalidate that query and refetch
  I-->>B: bye, after 240 s
  B->>I: reconnect after 1 s
```

| Message | The client does |
|---|---|
| `hello` | Refetches everything on screen |
| `update` | Invalidates the matching query |
| `resync` | Refetches everything; some messages were missed |
| `bye` | Nothing. The browser reconnects by itself |
| comment every 20 s | Nothing. It keeps proxies from closing the line |

**The channels are chosen when a stream opens**, from the cookies sent with it. A new phone has no cookie yet, so the menu opens its stream only once it knows its table. When two tables merge, the phones of the one that ended reconnect. A tab that opens or signs in later asks the tab holding the stream to reconnect.

If the Redis subscription drops, the instance ends its streams instead of leaving them silently deaf. A reconnect that gets 503 makes `EventSource` stop for good, so the client wrapper creates a new one with a growing wait, and starts polling after 10 s without a stream. One tab holds the stream and shares it through `BroadcastChannel`. Diners' streams close when the tab is hidden.

### 4.3 Printing

```mermaid
stateDiagram-v2
  direction LR
  [*] --> Queued: same transaction as the round
  Queued --> Claimed: agent, for 60 s
  Claimed --> Printed
  Claimed --> Queued: claim ran out before printing began
  Claimed --> Failed: nothing reached the paper
  Claimed --> NeedsCheck: stopped part-way
  Queued --> Expired: older than 10 min
  Queued --> Cancelled: the order changed before it printed
```

**One job is one try at one printer.** What takes over is a new job: a failed slip on the backup printer, one that stopped part-way on the same printer with "POSSIBLE DUPLICATE" on it, and then on the backup. `handled_at` says that nobody has to look at a job any more. The list on the counter is every job without it. The rule is `PrintJob::finish` in [`printing.rs`](../backend/crates/domain/src/printing.rs).

**Where a job comes from.** `change_round` compares the kitchen's tickets before and after, and saves the jobs in the same transaction. Nothing waits for a printer. If the first slip isn't on paper yet, one `UPDATE` takes it back and the new slip has the whole order.

**What travels.** The server writes a slip as JSON with a format number ([`print-protocol`](../backend/crates/print-protocol/src/lib.rs)), and the agent draws it as a picture with its own font. The preview is the same picture. An agent that is too old for a format prints a notice instead of nonsense, and reports a failure.

**What the agent does with a printer.** It asks how the printer is, sends nothing if there is no paper, sends the picture in strips of 128 rows, asks "are you done?", and asks how it is once more. A printer that never answers is "Status not available", and its slips count as printed when it took all the data. Each slip is finished within 52 s, before its claim runs out. After one failure the next slip doesn't wait out the retries again, or the backup would get it half a minute late.

**After a crash.** The agent writes to a journal before and after each slip, flushed to the disk. At the next start a slip without an end counts as part-way, and that answer goes out before the agent asks for work.

**When the restaurant is closed** the agent hangs up and asks `GET /agent/awake` once a minute. Two short values in Redis answer it, so a database that sleeps by itself can. Opening a shift or saving a print job changes the value.

The agent isn't a browser, so it sends its credential in an `Authorization` header instead of a cookie, and can reach only `/api/agent/*`. It hears that something waits, never what happens in the restaurant. The agent owns the physical connection; the server owns routing. Failure behaviour is in FR-INT-03.

### 4.4 AI Waiter

1. Questions about allergies, health or halal never reach the model. `ai_waiter/safety.rs` answers them from the recorded facts.
2. Otherwise the server writes the instructions, with the menu, weather and basket, and asks Gemini once. There is no second turn: the reply text for a basket change is written by our own code.
3. Each tool call becomes a proposed edit. The domain checks the dish, stock and quantity, and takes the price from the menu.
4. After 8 s, on any fault, or above a limit, the built-in rules answer, and the reply says `"mode": "basic"`.
5. The phone puts the changes in its basket. Nothing here can send an order.

### 4.5 Security

- **Cookies** are `HttpOnly`, `Secure`, `SameSite=Lax`: `kopi_guest` for a phone, made when it scans, and `kopi_device` for a staff device, kept 400 days, the longest a browser allows. Each holds 256 random bits, and only the SHA-256 hash is stored. Nothing is signed, so there is no secret to set or change.
- **Other websites.** A request that changes something is refused when the browser says another site made it (`Sec-Fetch-Site`). This replaces the planned `Origin` check, which needed the site's address as a setting on every host. A page can't change this header. Browsers too old to send it still have `SameSite=Lax`.
- **Who may do what.** `domain/src/staff.rs` has one table of roles and permissions, and every staff command asks it. A test reads the table in the requirements document and compares every cell. The server also sends each person their list, but only so the screen can hide buttons.
- **Devices.** A one-time code registers a device: 10 minutes from the owner's screen, an hour from `posctl setup-code`. Who is signed in is stored with the device, so removing a person or a device takes effect at its next request.
- **PINs** use `argon2id` (19 MiB, 2 rounds). A try is counted **before** the PIN is checked, so many guesses at once still get only five.
- **Limits.** 40 guest changes in 10 seconds for each phone, and 2,000 for each address, because a whole restaurant shares one. If the counters are down, diners can still order. The address comes from `X-Forwarded-For`, which our own proxies set.
- **The log** is written in the same transaction as the change, so there is never one without the other. There is no code that edits or deletes an entry.
- **QR keys** hold 100 random bits. The address of a table's menu holds the key, not the number, and once a phone has joined, the page moves on to `/menu`, so the key doesn't stay in the address bar. Anyone with a photo of the code can still join while the table is open: the owner can require staff to open tables, staff accept every order, and a new code stops the old print.
- **Approval grants** are used with one guarded update: `used_at` changes from NULL where action, target, amount and expiry all match. Zero rows means refused.
- **Logs** hold the path but never the query string, and configuration hides connection strings.

## 5. Database

### 5.1 R1 tables

```mermaid
erDiagram
  outlets ||--o{ zones : has
  zones ||--o{ dining_tables : has
  dining_tables ||--o{ session_tables : "covered by"
  table_sessions ||--o{ session_tables : covers
  table_sessions ||--o{ guests : joins
  table_sessions ||--o{ basket_lines : holds
  table_sessions ||--o{ service_requests : raises
  table_sessions ||--o{ order_rounds : places
  order_rounds ||--|{ order_line_items : contains
  order_rounds ||--o{ kitchen_tickets : "split into"
  menu_categories ||--o{ menu_items : groups
  menu_items }o--o{ option_groups : "uses, by ID in extras"
  stations ||--o{ menu_items : makes
  stations ||--o{ kitchen_tickets : cooks
  menu_items ||--o{ daily_portions : limits
  table_sessions ||--o{ bills : billed
  bills ||--o{ order_rounds : covers
  bills ||--o{ payments : "paid by"
  payments ||--o{ refunds : "returned by"
  shifts ||--o{ payments : takes
  shifts ||--o{ refunds : gives
  shifts ||--o{ cash_movements : records
  staff ||--o{ approval_grants : approves
  print_agents ||--o{ printers : drives
  printers ||--o{ print_jobs : prints
```

Every table has a UUIDv7 `id` unless a key is shown, and `outlet_id` where a query filters by it. "v" marks a `version` column. Money ends in `_sen`; times end in `_at`.

| Step | Table | Columns beyond `id` | Indexes |
|---|---|---|---|
| B0 | `outlets` v | code(40), name(80), timezone(64), day_end_hour, menu_version, created_at | unique code |
| B0 | `daily_counters` | **outlet_id, business_date**, last_value | primary key |
| B0 | `outbox` | channel(80), event(64), entity_id, entity_version, occurred_at, published_at | (published_at, occurred_at) |
| B1 | `outlet_settings` | **outlet_id, setting_key(64), effective_from**, value text | primary key |
| B1 | `menu_categories` | outlet_id, name(60), position | – |
| B1 | `menu_items` v | outlet_id, category_id, legacy_id(120), name(120), description text, price_sen, prep_minutes, remarks(200), halal_status(24), allergens_recorded, tax_class(24), photo_url(500), icon(24), tint_from(7), tint_to(7), is_best_seller, is_today_special, is_available, position, archived_at | unique (outlet_id, legacy_id) |
| B1 | `item_labels` | **item_id, kind(16), position**, value(80): tags, aliases, note chips, allergens, weather | primary key |
| B1 | `order_rounds` v | outlet_id, order_number, business_date, table_label(20), guest_hash(64), source(24), status(24), counter_note(200), void_reason(200), last_edit_summary(500), last_edit_at, created_at, updated_at. B3 added table_session_id, indexed; B4 added is_rush and estimate_minutes; B5 adds settled_at | (outlet_id, business_date, status), (outlet_id, status), (guest_hash, business_date) |
| B1 | `order_line_items` | round_id, position, menu_item_id, name(120), unit_price_sen, quantity, note(200), tax_class(24), swapped_from(120). B3 added guest_id; B4 added choices text | (round_id) |
| B1 | `payments`, `idempotency_keys`, `ai_suggestions` | See the [migration](../backend/crates/migration/src/m20261231_000002_menu_and_orders.rs). Only the import writes payments, with the method `legacy_unknown` | in the migration |
| B2 | `staff` v | outlet_id, name(80), role(24), is_approver, pin_hash(200), archived_at | in the [migration](../backend/crates/migration/src/m20270101_000003_staff_and_audit.rs) |
| B2 | `devices` | outlet_id, name(80), token_hash(64), registered_by, staff_id, signed_in_until, last_used_at, revoked_at, created_at | token_hash |
| B2 | `device_codes` | **code_hash(64)**, outlet_id, created_by, expires_at, used_at | primary key |
| B2 | `pin_attempts` v | **device_id, staff_id**, failures, locked_until | primary key |
| B2 | `approval_grants` | outlet_id, action(40), target_id, amount_sen, requested_by, approved_by, expires_at, used_at | – |
| B2 | `audit_entries` | outlet_id, actor_id, approver_id, device_id, action(60), target(160), before_values text, after_values text, business_date, created_at | (outlet_id, business_date, id) |
| B3 | `zones` v, `dining_tables` v | outlet_id, name(60), archived_at; outlet_id, zone_id, label(20), qr_key(64), base_status(24), archived_at | unique qr_key |
| B3 | `table_sessions` v | outlet_id, label(20), status(24), merged_into_id, business_date, opened_at, closed_at | (outlet_id, status) |
| B3 | `session_tables` | session_id, table_id, open_table_key null, joined_at, left_at | **unique open_table_key**, (session_id) |
| B3 | `guests` | session_id, token_hash(64), guest_number, nickname(30). The colour follows from the number | unique token_hash, (session_id) |
| B3 | `basket_lines` | session_id, guest_id, menu_item_id, quantity, note(200), from_ai, added_at. The phone makes the ID. B4 added wanted text | (session_id) |
| B3 | `service_requests` | outlet_id, session_id, kind(24), asked_at, acknowledged_by, acknowledged_at | (outlet_id, acknowledged_at), (session_id, kind) |
| B4 | `stations` v | outlet_id, name(40), archived_at | in the [migration](../backend/crates/migration/src/m20270103_000005_menu_depth_and_kitchen.rs) |
| B4 | `option_groups` v | outlet_id, name(80), name_in text, min_choices, max_choices, choices text, archived_at | in the migration |
| B4 | `daily_portions` | **menu_item_id, business_date**, portions_left | primary key |
| B4 | `kitchen_tickets` v | outlet_id, round_id, station_id null, status(24), lines text, prep_minutes, created_at, started_at, ready_at, dismissed_at | by round; by outlet and status |
| B4 | More columns | `menu_items`: station_id, extras text. `menu_categories`: name_in text. `outlets`: service_mode(24), extra_minutes, service_until | – |
| B5 | `bills` v | outlet_id, table_session_id, bill_number, label(20), is_takeaway, status(24), pricing text, lines text, discount text, gross_sen, discount_sen, net_sen, service_charge_sen, taxes text, total_sen, split_kind(24), parts text, rounding_sen, business_date, issued_by, issued_at, settled_at, settled_on, settled_shift_id | **unique (outlet_id, bill_number)**; by session, status, settled_on, shift |
| B5 | `refunds` | outlet_id, bill_id, payment_id, shift_id, method(24), amount_sen, rounding_sen, is_undo, reason(200), given_by, approved_by, business_date, created_at | by bill, shift, day |
| B5 | `shifts` v | outlet_id, open_drawer_key(80) null, status(24), float_sen, opened_by, opened_at, business_date, counted_sen, counted_by, counted_at, report text, closed_at | **unique open_drawer_key** |
| B5 | `cash_movements`, `shift_corrections` | shift_id, kind(24), amount_sen, reason(200), created_by, created_at; shift_id, counted_sen, reason(200), created_by, approved_by, created_at | – |
| B5 | More columns | `payments`: bill_id, shift_id, part, rounding_sen, tendered_sen, reference(80), taken_by, voided_at, voided_by, void_reason(200). `order_rounds`: bill_id, is_takeaway, voided_sen. `outlets`: last_bill_number | by bill, by shift |
| P1 | `print_agents` | outlet_id, name(40), token_hash(64), program(20), ticket_format, last_seen_at, revoked_at, created_at | unique token_hash |
| P1 | `printers` | outlet_id, print_agent_id, name(40), paper_dots, status(24), removed_at. The agent makes the ID | – |
| P1 | `print_routes` | **outlet_id, purpose(40)**, printer_id. The purpose is `kitchen`, `backup` or a station's ID | primary key |
| P1 | `print_jobs` v | outlet_id, printer_id, kind(24), round_id, ticket_id, station_id null, label(80), body text, is_copy, is_duplicate, is_backup, status(24), trouble(24), claimed_until, handled_at, created_at | (outlet_id, status, created_at), (ticket_id) |

**Why sizes, sets, translations and choices are text and not tables.** The first design had seven more tables for them. They are always read and written together with their dish, option group or order line, and no query ever filters by them. As tables, the menu would take seven more reads, and every basket change too. So each is one JSON text in the row it belongs to, with its own type in [`entities/json.rs`](../backend/crates/infra/src/entities/json.rs), and the domain checks it before it is saved. Sizes and options keep an ID of their own, so a renamed size is still the same size in a basket.

**Why a bill is one row.** Its lines, taxes and parts are a frozen copy that is always read together, so they are text in the bill's row. Everything a report filters or adds up (dates, shift, net) has a column. Payments and refunds are rows of their own, because they never change and arrive one by one. Tax rates needed no table: settings already have a date from which they apply, and each bill keeps a copy of its rates.

### 5.2 First migration

[`m20261230_000001_foundation.rs`](../backend/crates/migration/src/m20261230_000001_foundation.rs) creates the three B0 tables with SeaORM's builder. [`m20261231_000002_menu_and_orders.rs`](../backend/crates/migration/src/m20261231_000002_menu_and_orders.rs) adds B1's. Each step adds its own migration, so a table never exists before the code that uses it.

### 5.3 How each portability rule is met

| Rule | Met by |
|---|---|
| Builder migrations only | `crates/migration`. The one place with SQL text is the test helper that creates scratch databases |
| UUIDv7 made in Rust | `Uuid::now_v7()`, `auto_increment = false`, `exec_without_returning` |
| Money is `BIGINT` sen | `MoneySen(i64)`, checked arithmetic. Contract test beyond 53 bits |
| Enums as text | The domain's `text_enum!` gives each enum its words, stored in `VARCHAR(24)`. An unknown word in a row is an error, not a panic |
| Explicit string lengths | `string_len` in migrations **and** a check in the domain, because SQLite ignores column lengths |
| UTC time | `BIGINT` milliseconds. The builder's date columns on MySQL keep whole seconds only, so a saved time would come back different |
| `BusinessDate` | Worked out in Rust, stored as `DATE` |
| No special features | No partial indexes, arrays, JSON filters, `LISTEN` or advisory locks |
| One open session per table | `session_tables.open_table_key` is the table ID while open and NULL after. All three databases allow many NULLs in a unique index. The key is on the link table, so a merged session can hold several |
| Optimistic locking | `WHERE version = ?`; zero rows is `RepoError::VersionConflict` |
| Deadlock and busy errors | `retry::on_busy` reruns the whole transaction up to 3 times, with random waits |
| Daily numbers | 5.4 |
| Opaque JSON | `reply`, `before`, `after`, `extras`, `name_in`, `choices`, `wanted`, `lines`, `pricing`, `taxes`, `parts`, `report` and `body` are text and never filtered |

SQLite transactions start with `BEGIN IMMEDIATE`. Otherwise a transaction that reads before it writes fails with "busy" at once, without waiting.

### 5.4 Counters many people change at once

The brief asked for a version check on the daily order number. Only one waiting order can win each attempt, so with three retries some orders fail in a rush. Measured on this machine, orders lost:

| Orders at once | Version check, PostgreSQL 16 | Version check, MySQL 8.0 | One-step update, all three |
|---|---|---|---|
| 5 | 0 | 0 | 0 |
| 20 | 3 | 1 | 0 |
| 40 | 7 | 10 | 0 |

So counters use one guarded update inside the order's transaction, and the row lock makes the others wait their turn:

- Order number: `last_value = last_value + 1`, then read it back in the same transaction.
- Portions: `portions_left = portions_left - n WHERE portions_left >= n`. Zero rows means not enough.

The day's row is created **before** the transaction starts. Creating it inside many parallel transactions risks deadlocks on MySQL. Dishes are always updated in ID order for the same reason.

A table's visit uses a lock too (4.1). Everything else keeps the version check. A version conflict is never retried blindly: the command reloads and lets the domain decide again.

### 5.5 Adding another database

PostgreSQL, MySQL 8 and SQLite are the only ones in scope. A new one needs a decision first, then:

1. Confirm SeaORM has a driver. SQL Server needs the paid SeaORM X.
2. Add its feature in the workspace `Cargo.toml`.
3. Add a `Dialect` variant and its begin, busy, duplicate and too-long rules in `infra/src/dialect/`.
4. Add it to the CI matrix, and pass the contract tests without changing them.
5. Test its pooler with `posctl check-db`, and write down its connection rules in the developer guide.
6. Pass the go-live checks for a new customer database.

## 6. API

All paths start with `/api`. JSON uses `camelCase`, amounts are whole sen, and times are ISO 8601 in UTC. The generated description is [`openapi.json`](../frontend/src/api/openapi.json).

| Who | Endpoints | Step |
|---|---|---|
| Anyone | `GET /health/live`, `GET /health/ready` | B0, built |
| Anyone | `GET /menu` (ETag from `menu_version`, read from the database), `GET /outlet`, `GET /weather` | B1, built |
| Guest | `POST /guest/ai/messages` | B1, built |
| Guest | `POST /guest/session` (QR key), `GET /guest/session`, `PUT /guest/nickname` | B3, built |
| Guest | `GET /guest/basket`, `PUT, DELETE /guest/basket/lines/{id}`, `DELETE /guest/basket/sold-out` | B3, built |
| Guest | `POST /guest/rounds`, `GET /guest/rounds`, `POST /guest/rounds/{id}/copy` | Built. Copy since B4 |
| Guest | `POST /guest/service-requests`, `GET /guest/bill` | B3, built. Bill since B5 |
| Staff | `GET /staff/door`: what the entrance shows, and what the person may do | B2, built |
| Staff | `POST /staff/devices`, `/staff/sign-in`, `/staff/sign-out`, `/staff/approvals`, `PUT /staff/pin` | B2, built |
| Staff | `GET /rounds`, `PATCH /rounds/{id}`, `POST /rounds/{id}/accept`, `/start`, `/ready`, `/serve`, `/cancel` | B1, built |
| Staff | `POST /rounds/{id}/rush`, `PUT /service`: Normal, Busy or Paused. A void is `/cancel` after accepting, with an approval | B4, built |
| Staff | `GET /tables`, `PUT /tables/{id}/state`, `POST /sessions`, `GET /sessions/{id}`, `POST /sessions/{id}/move`, `/merge`, `/split`, `/rounds`, `/close`, `POST /service-requests/{id}/acknowledge` | B3, built |
| Kitchen | `GET /kitchen/tickets`, `POST /kitchen/tickets/{id}/start`, `/ready`, `/dismiss` | B4, built |
| Menu | `POST /menu/items`, `PUT, DELETE /menu/items/{id}`, `POST /menu/items/{id}/availability`, `POST /menu/categories`, `PUT /menu/categories/{id}`, `POST /menu/photos` | B1, built |
| Menu | `PUT /menu/items/{id}/portions`, `POST /menu/options`, `PUT, DELETE /menu/options/{id}` | B4, built |
| Admin | `POST /admin/stations`, `PUT, DELETE /admin/stations/{id}` | B4, built |
| Billing | `POST /sessions/{id}/bill`, `GET /bills?date=`, `GET /bills/{id}`, `POST /bills/{id}/reopen`, `PUT /bills/{id}/splits`, `/discount`, `POST /bills/{id}/payments`, `POST /payments/{id}/void`, `/refunds` | B5, built |
| Shifts | `GET, POST /shifts`, `GET /shifts/current`, `/shifts/{id}`, `POST /shifts/{id}/cash`, `/count`, `/close`, `/corrections` | B5, built |
| Admin | `GET /admin/reports/sales?from=&to=` | B5, built |
| Admin | `GET, PUT /admin/settings` | B1, built |
| Admin | `GET, POST /admin/staff`, `PUT, DELETE /admin/staff/{id}`, `PUT /admin/staff/{id}/pin` | B2, built |
| Admin | `GET /admin/devices`, `POST /admin/devices/code`, `DELETE /admin/devices/{id}`, `GET /admin/audit?date=&before=` | B2, built |
| Admin | `POST /admin/zones`, `PUT, DELETE /admin/zones/{id}`, `POST /admin/tables`, `PUT, DELETE /admin/tables/{id}`, `POST /admin/tables/{id}/key` | B3, built |
| Admin | `GET /admin/printing`, `POST /admin/printing/code`, `DELETE /admin/printing/agents/{id}`, `PUT /admin/printing/routes/{purpose}` | P1, built |
| Staff | `GET /printing`, `POST /printing/jobs/{id}/print`, `/done`, `POST /rounds/{id}/print` | P1, built |
| Agent | `POST /agent/connect`, `GET /agent/awake`, `/events`, `/jobs`, `/managers`, `POST /agent/report`, `/jobs/{id}/claim`, `/result`, `/again`, `/printers`, `/printers/{id}/remove`, `/disconnect`. Not in `openapi.json`: both sides use the Rust types in `print-protocol` | P1, built |
| Live | `GET /events` | B1, built |
| Staging | `GET /staging/stream`, `POST /staging/ping`, only with `STAGING_PROBES=on` | B0. Removed in B6, after the staging check has been run |

**Photos.** `POST /menu/photos {"format":"webp"}` returns one link for 320 pixels and one for 640. The browser resizes the photo and sends each size there. Safari can't make WebP, so it asks for `jpeg`. The 640 address goes into the dish; the small one is the same name ending in `-320`.

Sending the basket (`Idempotency-Key: 01a2c603-…`). The body names the lines the phone was showing:

```json
{ "lineIds": ["01a2c5ff-41b0-7c11-9a55-0d6f2b7a1e90"] }
```

The reply, shortened. `expectedAt` is when it should be ready; the phone counts down from it and rounds to 5 minutes:

```json
{
  "id": "01a2c603-d0ea-7338-9296-92817b7c465d",
  "orderNumber": 42,
  "status": "new",
  "isRush": false,
  "expectedAt": "2027-01-01T04:45:00Z",
  "lines": [
    { "id": "01a2c603-d0ec-74a1-961e-26df9641e9e4", "name": "Gula Melaka Pandan Latte",
      "quantity": 2, "unitPriceSen": 1550, "lineTotalSen": 3100, "note": "Less sweet",
      "choices": [
        { "kind": "size", "id": "01a2…", "name": "Large", "priceSen": 0 },
        { "kind": "option", "id": "01a2…", "name": "Iced", "priceSen": 100 } ] }
  ],
  "version": 1
}
```

`unitPriceSen` already contains the size and every option. `priceSen` on a choice only says what it added. What a diner wants travels as IDs, and the server looks up every price:

```json
{ "dishId": "01a2…", "quantity": 2, "note": "", "isNew": true,
  "wanted": { "sizeId": "01a2…", "optionIds": ["01a2…"], "partIds": [] } }
```

A sold-out dish (422):

```json
{ "code": "lines_unavailable", "message": "Some dishes just sold out.",
  "lines": [{ "lineId": "01a2c603-…", "name": "Heritage Sarawak Laksa", "reason": "sold_out" }] }
```

`reason` is `sold_out`, `not_enough` (fewer portions than asked for) or `choose_again` (a size or option is gone, or a choice is missing).

The basket (`GET /guest/basket`, and the reply to every change). `myTotals` has the same shape as `totals`. `problem` uses the words of `reason` above, and such a line isn't counted in the totals:

```json
{ "lines": [{ "id": "01a2c5ff-…", "dishId": "01a2b0…", "name": "Heritage Sarawak Laksa", "unitPriceSen": 1650,
              "quantity": 1, "note": "", "guestId": "01a2c5f0-…", "isMine": true, "fromAi": false,
              "wanted": { "sizeId": null, "optionIds": [], "partIds": [] }, "choices": [], "problem": null }],
  "totals": { "netSen": 1650, "serviceChargeSen": 0, "taxes": [{ "class": "fnb", "rateBp": 600, "amountSen": 99 }], "totalSen": 1749 },
  "myTotals": { }, "wait": { "from": 15, "to": 20 } }
```

| Error | HTTP | `code` |
|---|---|---|
| Bad shape | 400 | `bad_request` |
| Not signed in, no table scanned, or the table was closed | 401 | `not_signed_in`, `no_guest`, `session_closed` |
| A wrong PIN or device code | 401 | `wrong_pin` with `triesLeft`, `wrong_code` |
| Role not allowed, or another website asked | 403 | `not_allowed`, `other_site` |
| Needs a manager | 403 | `approval_needed`, with `amountSen`. The screen gets a grant from `POST /staff/approvals`, then sends the same request again with `approvalId` |
| Only staff may open this table | 403 | `ask_staff` |
| Not found, or a QR code that is no longer in use | 404 | `not_found`, `wrong_qr` |
| Someone else changed it | 409 | `version_conflict`, `basket_already_sent`, `table_taken`, `already_paid`, `duplicate` |
| A rule says no (`DomainError`) | 422 | `rule_violation` with `field`, `invalid_transition`, `lines_unavailable`, `ordering_paused` |
| Too many requests, or five wrong PINs | 429 | `slow_down`, `pin_locked` |
| Database busy, live updates down, or no photo storage | 503 | `busy`, `live_updates_down`, `photos_off` |
| Anything unexpected | 500 | `internal`. Details go to the log only |

## 7. Frontend

### 7.1 Where each component goes

| Original | Now (`frontend/src/`) |
|---|---|
| `pages/MenuPage.jsx` | `features/guest-menu/MenuPage.tsx` |
| `components/MenuCard.jsx`, `SpotlightStrip.jsx` | `features/guest-menu/` |
| `components/CustomizeItemSheet.jsx`, `CartDrawer.jsx` | `features/basket/` |
| `components/AiWaiterDrawer.jsx` | `features/ai-waiter/` |
| `components/OrderTracker.jsx` | `features/order-tracker/` |
| `pages/CounterPage.jsx` | `features/order-board/CounterPage.tsx` |
| `OrderTicket` inside `CounterPage.jsx` | `features/order-board/OrderTicket.tsx` |
| `components/OrderOverrideModal.jsx` | `features/order-board/` |
| `components/MenuManagerPanel.jsx` | `features/menu-manager/MenuManagerPanel.tsx`, `DishEditorModal.tsx` |
| `components/TableQrModal.jsx` | `features/tables/` |
| `services/*.js` | Typed hooks in `api/queries.ts` (diners) and `api/staff.ts`, over `api/client.ts` |
| `utils/audioChime.js` | `shared/audioChime.ts` |
| `data/menuItems.js` | Removed. `formatRM` becomes `formatSen` in `shared/money.ts` |

New in B1: `features/admin/SettingsPage.tsx`. New in B2: `features/staff` (the entrance, PIN pad and approval) and the pages for staff, devices and the log in `features/admin`. Every staff page sits inside `StaffGate`. New in B3: `ScanPage`, `Notice` and `AskStaff` in `features/guest-menu`; the floor plan, a table's page, taking an order and the QR cards in `features/tables`; `TablesPage` in `features/admin`; `api/tables.ts`. New in B4: `features/kitchen` (the screen and the pace button); `DishChoices`, `ChoiceRows`, `OptionsDialog` and `PortionsDialog` in `features/menu-manager`; `Stations` in `features/admin`; `api/kitchen.ts`; `shared/ChoicePicker.tsx`, which diners and staff both use. Later: `features/billing`, `features/shifts`. What each keeps and gains is in section 3 of the brief.

**Rules.** Same markup, classes and wording. New components use the `@theme` colour tokens. A guest route never imports from a staff feature, and the bundle budget checks it.

**What a diner downloads first.** The menu page and the basket bar. The opened basket, the bill, the AI Waiter and the customise sheet follow as soon as the menu shows, and Malay or Chinese only when chosen. The budget counts the first part and checks both for staff code.

**Languages.** `i18n/guest.ts`, `bill.ts`, `staff.ts`, `people.ts`, `tables.ts`, `kitchen.ts` and `money.ts` hold the texts, apart, so diners don't download staff wording. The type checker refuses an unknown key; a text missing in Malay or Chinese shows in English. Dish names come with the menu in all three languages, and `shared/localMenu.ts` picks one in a single place. The server names basket and order lines in English, so the phone looks the local name up by ID.

### 7.2 Server state

| Query key | Refetched when |
|---|---|
| `['outlet']` | `SettingsChanged`, `ServiceChanged`, and when Busy or Paused runs out |
| `['menu']` | `MenuChanged`, `RoundSent`, because it counts portions |
| `['seat']` | `SessionChanged`, `SessionMerged`, `RequestChanged` |
| `['basket']` | `BasketChanged`, `RoundSent`, `MenuChanged`, `ServiceChanged` |
| `['rounds', 'mine']` | `RoundSent`, `RoundChanged`, `SessionChanged` |
| `['rounds', 'board']` | `RoundSent`, `RoundChanged` |
| `['kitchen']` | `RoundChanged`, which also announces every change of a ticket |
| `['door']`, `['people']`, `['devices']` | `StaffChanged`, or a reply that nobody is signed in |
| `['tables']`, `['tables', sessionId]` | `TablesChanged`, `RoundSent`, `RoundChanged`, `RequestChanged`, `BillChanged` |
| `['bill']` on a phone, `['bills', …]`, `['reports', …]` | `BillChanged` |
| `['shifts', …]` | `ShiftChanged`, and after every payment on this screen |

| Action | Shown before the server replies? | If it fails |
|---|---|---|
| Basket add, change, remove | Yes | Without a connection: keep it and try again every 3 s. Refused: show the server's basket and say why |
| Sold-out toggle, kitchen start and ready | Yes | Put back the previous state, show a toast |
| Send order, payment, void, discount, close shift | **Never** | Button stays disabled with a spinner. Order retries reuse the same key |

Zustand holds only basket changes that the server doesn't have yet (saved on the phone), open drawers, language and sound. Server data never goes there.

## 8. Folder structure and tests

The structure is section 11 of the brief. The agent's logic is in `print-agent/core`, which has no window and runs in tests; `print-agent/src-tauri` is the window, the tray icon and the credential's safe.

| Layer | Tool | Covers | Runs |
|---|---|---|---|
| Domain | `cargo test`, `proptest` | Money, transitions, splits, dates | Every pull request |
| Repositories | `infra/tests/contract.rs` | Section 5 on three databases | Every pull request, one job each |
| Event bus | `infra/tests/redis_bus.rs` | Delivery between instances, dropped subscriptions | Every pull request |
| API | `api/tests` | Permissions, codes, retries, races, on three databases because races differ | Every pull request |
| Types | `npm run api:generate`, then `git diff` | Rust and TypeScript agree | Every pull request |
| Screens | Vitest, Playwright with a mocked API | Money and basket rules, 226 baseline pictures, behaviour | Every pull request |
| Whole app | Playwright, `npm run test:live` | Two or three browsers on the real server with SQLite | Every pull request |
| One-server setup | `deploy/` in CI | Starts the real images, makes a setup code, backs up and restores | Every pull request |
| Slips | `print-protocol/tests` | Every kind, both paper widths, three languages, dot by dot | Every pull request |
| Print agent | `print-agent/core/tests`: the real server, the real agent, a simulated printer | Every row of FR-INT-03 | Every pull request |
| Print agent's window | Playwright with a stand-in for the Rust side | Connect, Status, Printers, Jobs | Every pull request |
| Deployment | `scripts/staging-check.mjs` | Health, streams past 300 s, two instances | After each staging deploy |

| Race | Test | Step |
|---|---|---|
| Diner sends while the cashier merges | `api: send_during_merge` | B3 |
| Dish sells out in a basket | `api: sold_out_at_submit_names_the_dish_and_orders_nothing` | B1 |
| Two phones send the shared basket | `api: basket_sends_once` | B3 |
| Many order the last portions | `contract: last_portions`, `api: twenty_orders_for_the_last_five_portions_sell_exactly_five` | B4 |
| Two stations finish at once | `api: a_round_with_bar_and_kitchen_items_splits_into_two_tickets` | B4 |
| Many PIN guesses at once | `api: many_guesses_at_once_get_no_more_than_five_tries` | B2 |
| Two cashiers settle one bill | `api: settle_once` | B5 |
| A dish is served while its bill is paid | `api: serving_and_paying_together_still_close_the_table` | B5 |
| A payment arrives during the cash count | `api: paying_during_the_count` | B5 |
| A diner orders while the bill is made | `api: ordering_while_the_bill_is_made` | B5 |
| A shaky connection repeats a payment | `api: one_payment_however_often_it_is_sent`; `playwright: a payment is recorded once` | B5 |
| Two agents claim one job | `contract: claim_once`, `agent: two_programs_never_print_the_same_slip` | P1 |
| Network drops after commit | `api: same_key_returns_same_order`, `ten_taps_at_once_make_one_order`; `playwright: sending again after a lost connection` | B1 |

## 9. Hosting

- One customer, one deployment: its own server or Vercel projects, database and file storage, from the same code.
- **Two ways to run it.** On one server, `deploy/compose.yaml` runs Caddy (HTTPS), nginx (pages), the API and PostgreSQL. One copy of the API needs no Redis. On Vercel, instances share nothing, so Redis and S3 storage are needed.
- On Vercel both projects run in Singapore (`sin1`). On any host, whatever serves the pages passes `/api/*` to `BACKEND_URL`, so the browser sees one origin. That is why cookies can stay `SameSite=Lax` and the API sends no CORS headers. The setting is checked in `config/backendUrl.ts` (Vite, Vercel) and `nginx/10-backend-url.envsh` (Docker).
- The server refuses to start on Vercel with SQLite or with `EVENT_BUS=memory`.
- The pool is lazy: a server that starts while the database is down still answers `/health/live`.
- Migrations run before a new version goes live, and are additive within one release, so the old version keeps working during a deploy.
- **Changing host** needs no code change. The router and adapters are the same in `api/index.rs` and `crates/server`. Move the database with a backup, then point the domain at the new place.

## 10. Measurements

### 10.1 B0

Taken on one Linux machine with everything local, so they prove behaviour, not speed on Vercel.

| Check | Result |
|---|---|
| Contract tests | 12 of 12 on SQLite, PostgreSQL 16 and MySQL 8.0 |
| 40 parallel transactions, direct connection | 0 failed |
| The same through PgBouncer in transaction mode, normal settings | 40 of 40 failed: `prepared statement already exists` |
| The same with `DB_POOLED=on` | 0 failed, three runs |
| Two instances (one plain server, one Vercel binary run locally) sharing Redis, 6 streams for 330 s | 642 deliveries, 0 missed, 321 between instances, 95% within 10 ms. All 6 streams closed cleanly at 240 s and reconnected |
| SQL statements for the smallest write that also publishes an event | 5: `BEGIN`, insert, `COMMIT`, look for unsent events, mark as sent |
| Guest JavaScript | 128.4 kB gzip, unchanged |

**Not measured yet, because it needs the real accounts:** anything on Vercel itself, Prisma Postgres and its pooled address, and Upstash's command and memory use. Section 5 of the developer guide has the steps.

### 10.2 B1

| Check | Result |
|---|---|
| Rust tests | 108 passed. The 21 contract tests also passed on PostgreSQL 16 and MySQL 8.0 |
| 20 orders at once | 20 different numbers, none lost |
| Ten taps at once with one key | One order |
| SQL statements for one order | 16 |
| Guest JavaScript | 125.3 kB gzip, no staff code |
| Six sample photos | 4.9 MB before; each card photo is now under 80 kB |
| Import of a made-up old database (16 dishes, 6 orders, RM 152.32) | Totals agree to the sen on all three databases. A second import is refused |

**Not tested in B1:** a real Gemini key, a real S3 store, live weather, Safari, and the import of your real data. The machine used for building can't reach those.

### 10.3 B2

| Check | Result |
|---|---|
| Rust tests | 138 passed. The 25 contract tests also passed on PostgreSQL 16 and MySQL 8.0 |
| Permission table | Every built row, for every role, against the table in the requirements document |
| 200 phones on one address, browsing | None refused |
| Browser tests | 120 passed. Every diner picture is unchanged |
| Real server, real browsers | 7 of 7, on SQLite, and again through Caddy with HTTPS, nginx, the release build and PostgreSQL 16 |
| Guest JavaScript | 126.3 kB gzip, no staff code |
| Release build on 2 cores | 4 min 25 s, about 2.2 GB of memory in use |
| API memory after the live tests | 57 MB |
| Backup, delete, restore | Everything back. A cut-off backup file is refused and changes nothing |

**Not tested in B2:** building and starting the Docker images. The machine used for building can't download base images, so the same programs were run directly and the containers are tested by the CI job `one-server`. The copy of a backup to outside storage is also untested.

### 10.4 B3

| Check | Result |
|---|---|
| Rust tests | 168 passed. The 30 contract tests and 60 of the API tests also passed on PostgreSQL 16 and MySQL 8.0 |
| A diner sends while tables merge, many times over | Found and fixed on MySQL: a phone was told that its table had closed (4.1). Then no failure in 6 runs each on MySQL and PostgreSQL |
| Ten phones scan one free table at once | One visit, ten guests |
| From a tap to the other phone's screen, 40 taps, release build on one machine | Half within 23 ms, 95% within 31 ms. The network comes on top |
| SQL statements | 15 for one basket change, 22 for one order |
| Browser tests | 160 passed. The diner's pictures are unchanged, apart from the weather pop-up |
| Real server, real browsers | 11 of 11 on SQLite |
| Guest JavaScript | 125.4 kB gzip first, then 5.9 kB. No staff code |

**Not tested in B3:** printing the QR cards on a real printer, and scanning one with a real phone's camera. The tests open the address in the code.

### 10.5 B4

| Check | Result |
|---|---|
| Rust tests | 202 passed. The 34 contract tests and 73 of the API tests also passed on PostgreSQL 16 and MySQL 8.0 |
| 20 phones order the last 5 portions at once | Exactly 5 sold, in 6 runs each on MySQL and PostgreSQL |
| Two stations finish one order in the same moment | Always Ready, in 6 runs each on MySQL and PostgreSQL |
| SQL statements | 16 for one basket change, 24 for one order |
| Browser tests | 198 passed. The diner's earlier pictures are unchanged, apart from "Order again" |
| Real server, real browsers | 15 of 15 on SQLite. One of them follows a set and a latte through two stations |
| Guest JavaScript | 125.7 kB gzip first, then 11.4 kB. No staff code |

**Not tested in B4:** the Malay and Chinese wording by a native speaker, and the kitchen screen on a real tablet beside a hot stove. Nothing prints yet; that is step P1.

### 10.6 B5

| Check | Result |
|---|---|
| Rust tests | 242 passed. The 37 contract tests and 93 of the API tests also passed on PostgreSQL 16 and MySQL 8.0 |
| Worked examples 1 to 7 | Every figure, to the sen. A property test also makes random shifts with splits, deposits, voids and refunds: payments and sales agree in each |
| Two cashiers settle one bill; serving while paying; paying during the count | No failure in 5 full runs on PostgreSQL and 3 on MySQL |
| A B4 database with an open order | Upgraded, billed and paid |
| SQL statements | 30 to make a bill, 32 to take the payment that settles it, 24 for one order |
| Browser tests | 248 passed. The diner's earlier pictures are unchanged, apart from "View Bill" |
| Real server, real browsers | 17 of 17 on SQLite. One follows a table from the last dish to an empty table with two phones, cash and QR; one a refund, a blind count and a corrected Z-report |
| Guest JavaScript | 126.1 kB gzip first, then 14.5 kB. No staff code |

**Not tested in B5:** the tax rules by an accountant, real payments, and the Malay and Chinese wording by a native speaker. Receipts come with printing (P2).

### 10.7 P1

| Check | Result |
|---|---|
| Rust tests, server | 265 passed. The 40 contract tests and 106 of the API tests also passed on PostgreSQL 16 and MySQL 8.0 |
| The failure table, with the real server and a simulated printer | 12 of 12, in 6 runs without a failure: off, slow, silent, no paper, open cover, dropped line, paper that ends during a slip, a crash while printing, a pile of old slips, two agents, one printer that holds up no other, closed at night |
| Pictures of slips | 24: order, change, cancelled and test, on both paper widths, in three languages |
| The real program on Linux, operated with mouse and keyboard | Connected with a code, added a printer with a PIN, printed an accepted order, and kept printing with its window closed. The picture was rebuilt from the bytes the printer received |
| Size of a slip with two dishes at 576 dots | 34 kB. The brief measured 28 kB |
| Credential and slips in the logs | None |
| Browser tests | 260 for the main app, 7 for the agent's window. Without a printer the earlier pictures are unchanged, apart from the new tab on the owner's pages |
| Real server, real browsers | 17 of 17 on SQLite. The disk of the test machine filled up during the last two in the long run, so the last three ran again by themselves |

**Not tested in P1:** a real printer, so the step isn't finished until one network printer has printed a Chinese slip; the program on Windows, where only CI builds it; and the Malay and Chinese wording by a native speaker.
