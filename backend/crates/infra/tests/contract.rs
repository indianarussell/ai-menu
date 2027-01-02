//! One suite, run against whichever database `CONTRACT_DATABASE_URL` names.
//! Without it, SQLite in a temporary file. CI runs it once per database.
//!
//! Each test gets its own empty database, so tests can run in parallel.

use application::{RetryRecord, SuggestionStage, UnitOfWork};
use chrono::{DateTime, NaiveDate, TimeZone, Utc};
use domain::{
    AgentId, ApprovalAction, ApprovalGrant, Asked, AuditAction, AuditEntry, Back, BasisPoints,
    BasketLine, Bill, BillId, BusinessDate, CashKind, CashMove, Category, CategoryId, Channel,
    Choice, ChoiceId, DayEndHour, Device, DeviceId, DiningTable, Discount, Dish, DishDraft, DishId,
    DomainEvent, EventEnvelope, GrantId, GroupId, Guest, GuestId, HalalStatus, JobId, JobStatus,
    LineEdit, MoneySen, Mood, NewRound, Off, OptionGroup, OrderLine, OrderRound, OrderSource,
    Outlet, OutletCode, OutletId, OutletName, OutletSettings, PayMethod, Payment, PaymentId,
    PinAttempts, Plan, PrintAgent, PrintJob, PrintOutcome, Printer, PrinterId, PrinterStatus,
    Purpose, RepoError, RequestKind, Role, RoundId, RoundStatus, Routes, Selection, Service,
    ServiceMode, ServiceRequest, SessionId, SessionStatus, Shift, ShiftFacts, ShiftId, SlipKind,
    StaffId, StaffMember, Station, StationId, TableId, TableState, Tally, TaxClass, Tender, Ticket,
    TicketId, Till, Translated, Visit, Zone, ZoneId,
};
use infra::{Database, dialect::Dialect, self_check};
use sea_orm::{ConnectionTrait, Statement};
use uuid::Uuid;

struct TestDb {
    db: Database,
    server_url: Option<String>,
    name: String,
}

impl TestDb {
    async fn empty() -> Self {
        let name = format!("contract_{}", Uuid::now_v7().simple());
        let server_url = std::env::var("CONTRACT_DATABASE_URL").ok().filter(|u| !u.is_empty());
        let url = match &server_url {
            None => {
                let path = std::env::temp_dir().join(format!("{name}.db"));
                format!("sqlite://{}?mode=rwc", path.display())
            }
            Some(server) => {
                admin(server, &format!("CREATE DATABASE {name}")).await;
                let (base, _) = server.rsplit_once('/').expect("the URL needs a database name");
                format!("{base}/{name}")
            }
        };
        let dialect = Dialect::from_url(&url).unwrap();
        let db = Database::open(&url, dialect, 8, false).await.unwrap();
        Self { db, server_url, name }
    }

    async fn migrated() -> Self {
        let test = Self::empty().await;
        test.db.migrate_up().await.unwrap();
        test
    }

    async fn drop(self) {
        let Self { db, server_url, name } = self;
        db.close().await;
        match server_url {
            Some(server) => admin(&server, &format!("DROP DATABASE {name}")).await,
            None => {
                for suffix in ["", "-wal", "-shm"] {
                    let _ = std::fs::remove_file(
                        std::env::temp_dir().join(format!("{name}.db{suffix}")),
                    );
                }
            }
        }
    }
}

/// The one place outside migrations that sends SQL text: creating and dropping
/// scratch databases, which no builder covers.
async fn admin(url: &str, sql: &str) {
    let db = sea_orm::Database::connect(url).await.unwrap();
    let backend = db.get_database_backend();
    db.execute_raw(Statement::from_string(backend, sql.to_owned())).await.unwrap();
    db.close().await.unwrap();
}

fn outlet(code: &str) -> Outlet {
    Outlet {
        id: OutletId(Uuid::now_v7()),
        code: OutletCode::new(code).unwrap(),
        name: OutletName::new("Kopi & Hearth 茶室").unwrap(),
        timezone: chrono_tz::Asia::Kuala_Lumpur,
        day_end: DayEndHour::new(3).unwrap(),
        menu_version: 1,
        service: Service::NORMAL,
        created_at: moment(123),
        version: 1,
    }
}

fn moment(ms: i64) -> DateTime<Utc> {
    Utc.timestamp_millis_opt(1_798_617_000_000 + ms).unwrap()
}

fn event(at: DateTime<Utc>) -> EventEnvelope {
    EventEnvelope {
        id: Uuid::now_v7(),
        channel: Channel::Session { id: Uuid::now_v7() },
        event: DomainEvent::ProbeSent,
        entity_id: Uuid::now_v7(),
        entity_version: 1,
        occurred_at: at,
    }
}

async fn save(db: &Database, outlet: &Outlet) {
    let tx = db.begin().await.unwrap();
    tx.outlets().insert(outlet).await.unwrap();
    tx.commit().await.unwrap();
}

async fn load(db: &Database, code: &str) -> Option<Outlet> {
    let session = db.session().await.unwrap();
    session.outlets().find_by_code(&OutletCode::new(code).unwrap()).await.unwrap()
}

#[tokio::test]
async fn migrations_go_up_down_and_up_again() {
    let test = TestDb::empty().await;
    let steps = u32::try_from(test.db.pending_migrations().await.unwrap().len()).unwrap();
    assert!(steps >= 3);
    test.db.migrate_up().await.unwrap();
    test.db.migrate_up().await.unwrap();
    assert!(test.db.pending_migrations().await.unwrap().is_empty());
    save(&test.db, &outlet("one")).await;

    test.db.migrate_down(steps).await.unwrap();
    test.db.migrate_up().await.unwrap();
    assert!(load(&test.db, "one").await.is_none(), "the table should be new and empty");
    test.drop().await;
}

#[tokio::test]
async fn a_saved_outlet_reads_back_identical() {
    let test = TestDb::migrated().await;
    let saved = outlet("round-trip");
    save(&test.db, &saved).await;
    // Covers UUIDs, Chinese text and milliseconds in the timestamp.
    assert_eq!(load(&test.db, "round-trip").await, Some(saved));
    test.drop().await;
}

#[tokio::test]
async fn a_second_outlet_with_the_same_code_is_a_duplicate() {
    let test = TestDb::migrated().await;
    save(&test.db, &outlet("same")).await;
    let session = test.db.session().await.unwrap();
    let again = session.outlets().insert(&outlet("same")).await;
    assert!(matches!(again, Err(RepoError::Duplicate)), "{again:?}");
    drop(session);
    test.drop().await;
}

#[tokio::test]
async fn the_second_of_two_edits_is_a_version_conflict() {
    let test = TestDb::migrated().await;
    save(&test.db, &outlet("edited")).await;
    let first = load(&test.db, "edited").await.unwrap();
    let second = first.clone();

    let session = test.db.session().await.unwrap();
    let renamed = Outlet { name: OutletName::new("First edit").unwrap(), ..first };
    assert_eq!(session.outlets().update(&renamed).await.unwrap().version, 2);

    let late = Outlet { name: OutletName::new("Second edit").unwrap(), ..second };
    let result = session.outlets().update(&late).await;
    assert!(matches!(result, Err(RepoError::VersionConflict)), "{result:?}");
    drop(session);
    assert_eq!(load(&test.db, "edited").await.unwrap().name.as_str(), "First edit");
    test.drop().await;
}

#[tokio::test]
async fn dropping_a_transaction_undoes_every_write_in_it() {
    let test = TestDb::migrated().await;
    let tx = test.db.begin().await.unwrap();
    tx.outlets().insert(&outlet("gone")).await.unwrap();
    tx.outbox().append(&event(moment(0))).await.unwrap();
    drop(tx);

    assert!(load(&test.db, "gone").await.is_none());
    let session = test.db.session().await.unwrap();
    assert!(session.outbox().unpublished_before(moment(1), 10).await.unwrap().is_empty());
    drop(session);
    test.drop().await;
}

#[tokio::test]
async fn the_longest_allowed_strings_fit_their_columns() {
    let test = TestDb::migrated().await;
    // 80 characters and 240 bytes, so this also proves columns count characters.
    let name = "茶".repeat(OutletName::MAX);
    let code = "x".repeat(OutletCode::MAX);
    let saved = Outlet { name: OutletName::new(&name).unwrap(), ..outlet(&code) };
    save(&test.db, &saved).await;
    assert_eq!(load(&test.db, &code).await.unwrap().name.as_str(), name);
    test.drop().await;
}

#[tokio::test]
async fn text_that_is_too_long_never_gets_cut_silently() {
    let test = TestDb::migrated().await;
    let long = EventEnvelope {
        channel: Channel::Kitchen { station: "s".repeat(200) },
        ..event(moment(0))
    };
    let tx = test.db.begin().await.unwrap();
    let result = tx.outbox().append(&long).await;
    match test.db.dialect() {
        // SQLite has no column lengths. This is why the domain checks them.
        Dialect::Sqlite => assert!(result.is_ok()),
        Dialect::MySql | Dialect::Postgres => {
            assert!(matches!(result, Err(RepoError::TooLong)), "{result:?}");
        }
    }
    drop(tx);
    test.drop().await;
}

#[tokio::test]
async fn whole_numbers_beyond_53_bits_survive() {
    let test = TestDb::migrated().await;
    // Money uses the same BIGINT column type. A float would lose this last digit.
    for (code, value) in
        [("large", self_check::LARGEST_TESTED_AMOUNT.sen()), ("max", i64::MAX), ("min", i64::MIN)]
    {
        save(&test.db, &Outlet { menu_version: value, ..outlet(code) }).await;
        assert_eq!(load(&test.db, code).await.unwrap().menu_version, value);
    }
    test.drop().await;
}

#[tokio::test]
async fn order_numbers_restart_each_business_date() {
    let test = TestDb::migrated().await;
    let cafe = outlet("numbers");
    save(&test.db, &cafe).await;
    let day = |d| BusinessDate::from_date(NaiveDate::from_ymd_opt(2026, 12, d).unwrap());

    for (date, expected) in [(day(30), 1), (day(30), 2), (day(31), 1), (day(30), 3)] {
        test.db.prepare_daily_counter(cafe.id, date).await.unwrap();
        let tx = test.db.begin().await.unwrap();
        assert_eq!(tx.daily_counters().next(cafe.id, date).await.unwrap(), expected);
        tx.commit().await.unwrap();
    }

    let tx = test.db.begin().await.unwrap();
    let missing = tx.daily_counters().next(cafe.id, day(1)).await;
    assert!(matches!(missing, Err(RepoError::NotFound)), "{missing:?}");
    drop(tx);
    test.drop().await;
}

#[tokio::test]
async fn a_cancelled_order_gives_its_number_back() {
    let test = TestDb::migrated().await;
    let cafe = outlet("rollback");
    save(&test.db, &cafe).await;
    let date = cafe.business_date(moment(0));
    test.db.prepare_daily_counter(cafe.id, date).await.unwrap();
    for commit in [false, true] {
        let tx = test.db.begin().await.unwrap();
        assert_eq!(tx.daily_counters().next(cafe.id, date).await.unwrap(), 1);
        if commit {
            tx.commit().await.unwrap();
        }
    }
    test.drop().await;
}

#[tokio::test]
async fn forty_parallel_orders_get_forty_different_numbers() {
    let test = TestDb::migrated().await;
    let report = self_check::parallel_transactions(&test.db, 40).await.unwrap();
    assert!(report.passed(), "{report:?}");
    test.drop().await;
}

#[tokio::test]
async fn unsent_events_come_back_oldest_first_until_marked() {
    let test = TestDb::migrated().await;
    let (newer, older, recent) = (event(moment(200)), event(moment(100)), event(moment(9_000)));
    let tx = test.db.begin().await.unwrap();
    for e in [&newer, &older, &recent] {
        tx.outbox().append(e).await.unwrap();
    }
    tx.commit().await.unwrap();

    let session = test.db.session().await.unwrap();
    let cutoff = moment(5_000);
    let waiting = session.outbox().unpublished_before(cutoff, 10).await.unwrap();
    assert_eq!(waiting, vec![older.clone(), newer.clone()]);
    assert_eq!(session.outbox().unpublished_before(cutoff, 1).await.unwrap(), vec![older.clone()]);

    session.outbox().mark_published(&[older.id], moment(6_000)).await.unwrap();
    assert_eq!(session.outbox().unpublished_before(cutoff, 10).await.unwrap(), vec![newer]);
    drop(session);
    test.drop().await;
}

fn day(d: u32) -> BusinessDate {
    BusinessDate::from_date(NaiveDate::from_ymd_opt(2026, 12, d).unwrap())
}

fn names(ms: &str, zh: &str) -> Translated {
    Translated { ms: ms.into(), zh: zh.into() }
}

fn choice(name: &str, price: i64) -> Choice {
    Choice {
        id: ChoiceId::generate(),
        name: name.into(),
        name_in: names("", "大"),
        price: MoneySen::new(price),
        is_available: true,
    }
}

fn line_of(dish: &Dish, quantity: u32, note: &str) -> OrderLine {
    let wanted = Selection { size: dish.details.sizes.first().map(|s| s.id), ..Default::default() };
    let chosen = dish.choose(&wanted, &[]).unwrap();
    OrderLine::from_dish(dish, chosen, quantity, note).unwrap()
}

/// An outlet with one category and one dish that uses every column.
async fn cafe(db: &Database) -> (OutletId, Dish) {
    let cafe = outlet("cafe");
    save(db, &cafe).await;
    let category = Category {
        id: CategoryId::generate(),
        name: "Mains".into(),
        name_in: names("Hidangan Utama", "主食"),
        position: 0,
    };
    let draft = DishDraft {
        category: category.id,
        name: "Nasi Lemak 椰浆饭".into(),
        name_in: names("Nasi Lemak", "椰浆饭"),
        description: "x".repeat(1_000),
        description_in: names("", "香"),
        price: MoneySen::new(1890),
        sizes: vec![choice("Small", 1890), choice("Large", 2390)],
        groups: vec![],
        combo: vec![],
        station: None,
        prep_minutes: 12,
        tags: vec!["Spicy".into(), "Chef's Special".into()],
        aliases: vec!["nasi".into()],
        note_chips: vec!["Less spicy".into(), "Extra sambal".into()],
        remarks: "Contains peanuts".into(),
        allergens: Some(vec!["Peanut".into(), "Egg".into()]),
        halal: HalalStatus::MuslimFriendly,
        tax_class: TaxClass::Fnb,
        moods: vec![Mood::Rainy, Mood::Evening],
        photo_url: Some("/images/a.webp".into()),
        icon: "fries".into(),
        tint: ("#F6E1C8".into(), "#E9B996".into()),
        is_best_seller: true,
        is_today_special: false,
        is_available: true,
    };
    let dish = Dish::create(DishId::generate(), Some("nasi-lemak".into()), 5, draft).unwrap();
    let tx = db.begin().await.unwrap();
    tx.menu().insert_category(cafe.id, &category).await.unwrap();
    tx.menu().insert_dish(cafe.id, &dish).await.unwrap();
    tx.commit().await.unwrap();
    (cafe.id, dish)
}

fn new_round(dish: &Dish, number: i64, on: BusinessDate) -> OrderRound {
    let line = line_of(dish, 2, "No egg 不要蛋");
    let new = NewRound {
        number,
        business_date: on,
        session: None,
        table_label: "4".into(),
        is_takeaway: false,
        estimate_minutes: Some(15),
        guest_hash: Some("a".repeat(64)),
        source: OrderSource::Qr,
        lines: vec![line],
    };
    OrderRound::open(new, moment(number)).unwrap()
}

#[tokio::test]
async fn a_dish_reads_back_identical() {
    let test = TestDb::migrated().await;
    let (cafe, dish) = cafe(&test.db).await;
    let session = test.db.session().await.unwrap();
    assert_eq!(session.menu().dishes(cafe).await.unwrap(), std::slice::from_ref(&dish));
    assert_eq!(session.menu().find_dish(cafe, dish.id).await.unwrap(), Some(dish.clone()));
    let elsewhere = OutletId::generate();
    assert_eq!(session.menu().find_dish(elsewhere, dish.id).await.unwrap(), None);

    let mut copy = dish.clone();
    copy.id = DishId::generate();
    let again = session.menu().insert_dish(cafe, &copy).await;
    assert!(matches!(again, Err(RepoError::Duplicate)), "same old ID: {again:?}");
    drop(session);
    test.drop().await;
}

#[tokio::test]
async fn sold_out_and_a_price_edit_are_both_kept() {
    let test = TestDb::migrated().await;
    let (cafe, dish) = cafe(&test.db).await;
    let session = test.db.session().await.unwrap();
    let menu = session.menu();
    // The owner opened the editor. Meanwhile the kitchen marks the dish sold out, twice.
    menu.set_available(cafe, dish.id, false).await.unwrap();
    menu.set_available(cafe, dish.id, false).await.unwrap();

    let mut draft = dish.details.clone();
    draft.sizes[0].price = MoneySen::new(1990);
    draft.tags = vec!["Spicy".into()];
    draft.is_available = menu.find_dish(cafe, dish.id).await.unwrap().unwrap().details.is_available;
    let saved = menu.save_dish(&dish.with(draft).unwrap()).await.unwrap();
    let now = menu.find_dish(cafe, dish.id).await.unwrap().unwrap();
    assert_eq!(now, saved);
    assert_eq!((now.details.price.sen(), now.details.is_available), (1990, false));

    let late = menu.save_dish(&dish).await;
    assert!(matches!(late, Err(RepoError::VersionConflict)), "{late:?}");
    drop(session);
    test.drop().await;
}

#[tokio::test]
async fn an_archived_dish_leaves_the_menu_but_not_past_orders() {
    let test = TestDb::migrated().await;
    let (cafe, dish) = cafe(&test.db).await;
    let round = new_round(&dish, 1, day(30));
    let session = test.db.session().await.unwrap();
    session.rounds().insert(cafe, &round).await.unwrap();
    session.menu().archive_dish(cafe, dish.id).await.unwrap();
    assert!(session.menu().dishes(cafe).await.unwrap().is_empty());
    assert_eq!(session.rounds().find(cafe, round.id).await.unwrap(), Some(round));
    let twice = session.menu().archive_dish(cafe, dish.id).await;
    assert!(matches!(twice, Err(RepoError::NotFound)));
    drop(session);
    test.drop().await;
}

#[tokio::test]
async fn an_edited_round_reads_back_identical_and_only_once() {
    let test = TestDb::migrated().await;
    let (cafe, dish) = cafe(&test.db).await;
    let round = new_round(&dish, 1, day(30));
    let session = test.db.session().await.unwrap();
    session.rounds().insert(cafe, &round).await.unwrap();

    let mut edited = round.clone();
    let line = round.lines[0].id;
    edited
        .edit(
            vec![
                LineEdit::Swap { line, new: line_of(&dish, 1, "") },
                LineEdit::Add { new: line_of(&dish, 3, "Added by counter") },
            ],
            "Out of prawns",
            moment(50),
        )
        .unwrap();
    edited.cancel("Guest left", moment(60)).unwrap();
    let saved = session.rounds().save(&edited).await.unwrap();
    assert_eq!(saved.version, 2);
    assert_eq!(session.rounds().find(cafe, round.id).await.unwrap(), Some(saved));

    let late = session.rounds().save(&round).await;
    assert!(matches!(late, Err(RepoError::VersionConflict)), "{late:?}");
    drop(session);
    test.drop().await;
}

#[tokio::test]
async fn the_board_shows_today_and_anything_still_open() {
    let test = TestDb::migrated().await;
    let (cafe, dish) = cafe(&test.db).await;
    let old_open = new_round(&dish, 1, day(29));
    let mut old_done = new_round(&dish, 2, day(29));
    old_done.status = RoundStatus::Completed;
    let mut today_done = new_round(&dish, 3, day(30));
    today_done.status = RoundStatus::Served;
    let today = new_round(&dish, 4, day(30));
    let session = test.db.session().await.unwrap();
    for round in [&old_open, &old_done, &today_done, &today] {
        session.rounds().insert(cafe, round).await.unwrap();
    }
    let numbers = |rounds: Vec<OrderRound>| rounds.iter().map(|r| r.number).collect::<Vec<_>>();
    assert_eq!(numbers(session.rounds().board(cafe, day(30)).await.unwrap()), [4, 3, 1]);

    drop(session);
    test.drop().await;
}

#[tokio::test]
async fn settings_can_be_saved_twice_on_one_day() {
    let test = TestDb::migrated().await;
    let (cafe, _) = cafe(&test.db).await;
    let mut settings = OutletSettings { address: "1 Jalan Satok".into(), ..Default::default() };
    for rate in [500, 1000] {
        settings.service_charge = BasisPoints::new(rate).unwrap();
        let tx = test.db.begin().await.unwrap();
        tx.settings().put(cafe, &settings.to_rows(day(30))).await.unwrap();
        tx.commit().await.unwrap();
    }
    let session = test.db.session().await.unwrap();
    let rows = session.settings().all(cafe).await.unwrap();
    assert_eq!(OutletSettings::from_rows(&rows, day(30)).unwrap(), settings);
    drop(session);
    test.drop().await;
}

#[tokio::test]
async fn a_retry_key_works_once_per_phone() {
    let test = TestDb::migrated().await;
    let record = RetryRecord { body_hash: "b".repeat(64), result_id: Uuid::now_v7() };
    let session = test.db.session().await.unwrap();
    let keys = session.retry_keys();
    keys.claim("phone-1", "k", &record, moment(0)).await.unwrap();
    let again = keys.claim("phone-1", "k", &record, moment(1)).await;
    assert!(matches!(again, Err(RepoError::Duplicate)), "{again:?}");
    keys.claim("phone-2", "k", &record, moment(0)).await.unwrap();
    assert_eq!(keys.find("phone-1", "k").await.unwrap(), Some(record));
    assert_eq!(keys.find("phone-1", "other").await.unwrap(), None);
    drop(session);
    test.drop().await;
}

#[tokio::test]
async fn suggestions_come_back_newest_first_without_repeats() {
    let test = TestDb::migrated().await;
    let cafe = OutletId::generate();
    let (a, b) = (DishId::generate(), DishId::generate());
    let session = test.db.session().await.unwrap();
    let log = session.suggestions();
    for (dishes, at) in [(vec![a, b], 0), (vec![b], 100)] {
        log.record(cafe, "me", &dishes, SuggestionStage::Shown, day(30), moment(at)).await.unwrap();
    }
    log.record(cafe, "you", &[a], SuggestionStage::Shown, day(30), moment(200)).await.unwrap();
    let since = |at| log.dishes_since("me", SuggestionStage::Shown, day(30), moment(at));
    assert_eq!(since(0).await.unwrap(), [b, a]);
    assert_eq!(since(50).await.unwrap(), [b]);
    drop(session);
    test.drop().await;
}

fn payment(bill: Option<BillId>, shift: Option<ShiftId>, method: PayMethod, sen: i64) -> Payment {
    Payment {
        id: PaymentId::generate(),
        bill,
        round: None,
        part: 0,
        method,
        amount: MoneySen::new(sen),
        rounding: MoneySen::ZERO,
        tendered: None,
        reference: String::new(),
        shift,
        taken_by: None,
        void: None,
        business_date: day(30),
        created_at: moment(0),
    }
}

#[tokio::test]
async fn payment_totals_are_exact() {
    let test = TestDb::migrated().await;
    let (cafe, _) = cafe(&test.db).await;
    let session = test.db.session().await.unwrap();
    for sen in [self_check::LARGEST_TESTED_AMOUNT.sen(), 1] {
        let payment = payment(None, None, PayMethod::LegacyUnknown, sen);
        session.bills().add_payment(cafe, &payment).await.unwrap();
    }
    let total = session.bills().total_for_method(cafe, PayMethod::LegacyUnknown).await.unwrap();
    assert_eq!(total.sen(), self_check::LARGEST_TESTED_AMOUNT.sen() + 1);
    drop(session);
    test.drop().await;
}

/// A served round of one party, and a bill for it with everything on it: a
/// discount on a line and on the bill, two kinds of tax, and a split.
async fn billed(db: &Database, cafe: OutletId, dish: &Dish, number: i64) -> (Visit, Bill) {
    let visit = Visit::takeaway("Mei 美", day(30), moment(0)).unwrap();
    let round = new_round(dish, number, day(30));
    let mut round = OrderRound { session: Some(visit.id), ..round };
    round.accept(false, moment(1)).unwrap();
    let settings = OutletSettings {
        sst_number: "W10-1808-32000001".into(),
        ..OutletSettings::from_rows(&[], day(30)).unwrap()
    };
    let by = (day(30), StaffId::generate(), moment(2));
    let rounds = [round.clone()];
    let pricing = settings.pricing(false);
    let mut bill = Bill::issue(&visit, &rounds, pricing, |_| "Mains".into(), by).unwrap();
    let line = bill.lines[0].id;
    let some = |off, why: &str| Some(Discount::new(off, why).unwrap());
    let ten = BasisPoints::new(1000).unwrap();
    bill.set_discount(Some(line), some(Off::Percent(ten), "Cold 冷"), false).unwrap();
    bill.set_discount(None, some(Off::Amount(MoneySen::new(55)), "Regular"), false).unwrap();
    bill.split(Plan::Equally(3), false).unwrap();
    let tx = db.begin().await.unwrap();
    tx.visits().insert(cafe, &visit).await.unwrap();
    tx.rounds().insert(cafe, &round).await.unwrap();
    bill.number = tx.bills().next_number(cafe).await.unwrap();
    tx.bills().insert(cafe, &bill).await.unwrap();
    tx.bills().set_bill(&[round.id], Some(bill.id)).await.unwrap();
    tx.commit().await.unwrap();
    (visit, bill)
}

#[tokio::test]
async fn a_bill_reads_back_identical_with_its_money() {
    let test = TestDb::migrated().await;
    let (cafe, dish) = cafe(&test.db).await;
    let (visit, mut bill) = billed(&test.db, cafe, &dish, 1).await;
    assert_eq!(bill.number, 1);
    let session = test.db.session().await.unwrap();
    let bills = session.bills();
    assert_eq!(bills.find(cafe, bill.id).await.unwrap().unwrap(), bill);
    assert_eq!(bills.unpaid(cafe).await.unwrap(), [bill.clone()]);
    assert_eq!(bills.of_session(visit.id).await.unwrap(), [bill.clone()]);
    let round = &session.rounds().by_sessions(&[visit.id]).await.unwrap()[0];
    assert_eq!((round.bill, round.version), (Some(bill.id), 2));

    // Whoever comes second finds another version.
    assert!(bills.lock(cafe, bill.id, 1).await.unwrap());
    assert!(!bills.lock(cafe, bill.id, 1).await.unwrap());
    bill.version = 2;

    let till = Till {
        shift: ShiftId::generate(),
        staff: StaffId::generate(),
        on: day(31),
        now: moment(5),
    };
    let pay = |part, method, reference: &str| Tender {
        part,
        method,
        amount: None,
        tendered: None,
        reference: reference.into(),
    };
    let mut payments = vec![];
    for wish in [
        pay(0, PayMethod::Cash, ""),
        pay(1, PayMethod::DuitnowQr, "MBB 8812"),
        pay(2, PayMethod::Card, ""),
    ] {
        let is_cash = wish.method == PayMethod::Cash;
        let till = Till { now: moment(5 + i64::from(wish.part)), ..till };
        let taken = bill.take(&wish, &payments, &[], is_cash, till).unwrap();
        bills.add_payment(cafe, &taken).await.unwrap();
        payments.push(taken);
    }
    assert!(bill.settled.is_some());
    bills.save(&bill).await.unwrap();
    assert_eq!(bills.find(cafe, bill.id).await.unwrap().unwrap(), bill);
    assert!(bills.unpaid(cafe).await.unwrap().is_empty());
    assert_eq!(bills.settled(cafe, day(31), day(31)).await.unwrap(), [bill.clone()]);
    assert!(bills.settled(cafe, day(29), day(30)).await.unwrap().is_empty());
    assert_eq!(bills.settled_in(till.shift).await.unwrap(), [bill.clone()]);
    assert_eq!(bills.net_sales(cafe, day(31)).await.unwrap(), bill.totals.net);
    assert_eq!(bills.net_sales(cafe, day(30)).await.unwrap(), MoneySen::ZERO);
    assert_eq!(bills.payments_of(&[bill.id]).await.unwrap(), payments);
    assert_eq!(bills.payments_in(till.shift).await.unwrap(), payments);
    assert_eq!(bills.payments_on(cafe, day(31), day(31)).await.unwrap(), payments);
    assert_eq!(bills.payment(cafe, payments[1].id).await.unwrap().unwrap(), payments[1]);

    let back = MoneySen::new(100);
    let refund = bill.refund(&payments[2], &[], back, false, "Hair", None, till).unwrap();
    bills.add_refund(cafe, &refund).await.unwrap();
    let only = [refund];
    assert_eq!(bills.refunds_of(&[bill.id]).await.unwrap(), only);
    assert_eq!(bills.refunds_in(till.shift).await.unwrap(), only);
    assert_eq!(bills.refunds_on(cafe, day(31), day(31)).await.unwrap(), only);
    drop(session);
    test.drop().await;
}

#[tokio::test]
async fn a_voided_payment_says_who_and_why() {
    let test = TestDb::migrated().await;
    let (cafe, dish) = cafe(&test.db).await;
    let (_, mut bill) = billed(&test.db, cafe, &dish, 1).await;
    let till = Till {
        shift: ShiftId::generate(),
        staff: StaffId::generate(),
        on: day(30),
        now: moment(5),
    };
    let wish = Tender {
        part: 0,
        method: PayMethod::Cash,
        amount: None,
        tendered: Some(MoneySen::new(5000)),
        reference: String::new(),
    };
    let taken = bill.take(&wish, &[], &[], true, till).unwrap();
    let session = test.db.session().await.unwrap();
    session.bills().add_payment(cafe, &taken).await.unwrap();
    let Back::Void(void) = bill.take_back(&taken, &[], "Card, not cash", None, till).unwrap()
    else {
        panic!("the same shift")
    };
    session.bills().void_payment(taken.id, &void).await.unwrap();
    let found = session.bills().payment(cafe, taken.id).await.unwrap().unwrap();
    assert_eq!(found, Payment { void: Some(void), ..taken });
    drop(session);
    test.drop().await;
}

#[tokio::test]
async fn a_drawer_has_one_open_shift_and_its_report_stays() {
    let test = TestDb::migrated().await;
    let (cafe, _) = cafe(&test.db).await;
    let by = StaffId::generate();
    let float = MoneySen::new(20_000);
    let mut shift = Shift::open(float, by, day(30), moment(0)).unwrap();
    let second = Shift::open(float, by, day(30), moment(1)).unwrap();
    let session = test.db.session().await.unwrap();
    let shifts = session.shifts();
    assert!(shifts.current(cafe).await.unwrap().is_none());
    shifts.insert(cafe, &shift).await.unwrap();
    let is_taken = |result| matches!(result, Err(RepoError::Duplicate));
    assert!(is_taken(shifts.insert(cafe, &second).await));
    assert_eq!(shifts.current(cafe).await.unwrap().unwrap(), shift);

    let ice = CashMove::new(CashKind::Out, MoneySen::new(1250), "Ice 冰", by, moment(2)).unwrap();
    shifts.add_move(shift.id, &ice).await.unwrap();
    assert_eq!(shifts.moves(shift.id).await.unwrap(), std::slice::from_ref(&ice));

    assert!(shifts.lock_open(shift.id).await.unwrap());
    shift.version += 1;
    let facts = ShiftFacts {
        bills: &[],
        payments: &[],
        refunds: &[],
        earlier_payments: &[],
        earlier_refunds: &[],
        moves: &[ice],
        voided_orders: Tally { count: 1, amount: MoneySen::new(1890) },
    };
    shift.submit_count(MoneySen::new(18_700), by, &facts, moment(3)).unwrap();
    shifts.save(&shift).await.unwrap();
    assert!(matches!(shifts.save(&shift).await, Err(RepoError::VersionConflict)));
    shift.version += 1;
    assert_eq!(shifts.find(cafe, shift.id).await.unwrap().unwrap(), shift);
    assert!(!shifts.lock_open(shift.id).await.unwrap(), "no more money in a counted shift");
    assert!(is_taken(shifts.insert(cafe, &second).await), "not closed yet");

    shift.close(moment(4)).unwrap();
    shifts.save(&shift).await.unwrap();
    assert!(shifts.current(cafe).await.unwrap().is_none());
    shifts.insert(cafe, &second).await.unwrap();
    let newest: Vec<ShiftId> =
        shifts.recent(cafe, 9).await.unwrap().iter().map(|shift| shift.id).collect();
    assert_eq!(newest, [second.id, shift.id]);

    let fix = shift.correct(MoneySen::new(18_750), "A coin", by, Some(by), moment(5)).unwrap();
    shifts.add_correction(shift.id, &fix).await.unwrap();
    assert_eq!(shifts.corrections(shift.id).await.unwrap(), [fix]);
    drop(session);
    test.drop().await;
}

fn device(token: &str) -> Device {
    Device {
        id: DeviceId::generate(),
        name: "Kaunter 柜台".into(),
        token_hash: token.into(),
        registered_by: None,
        signed_in: None,
        last_used_at: moment(1),
        revoked_at: None,
        created_at: moment(1),
    }
}

#[tokio::test]
async fn staff_and_devices_survive_a_round_trip() {
    let test = TestDb::migrated().await;
    let place = outlet("staff");
    save(&test.db, &place).await;
    let session = test.db.session().await.unwrap();
    let aina = StaffMember::new("Aina 爱娜", Role::Owner, true, "$argon2id$x".into()).unwrap();
    session.staff().insert(place.id, &aina).await.unwrap();
    assert_eq!(session.staff().find(place.id, aina.id).await.unwrap(), Some(aina.clone()));
    assert_eq!(session.staff().find(OutletId::generate(), aina.id).await.unwrap(), None);
    let gone = StaffMember { archived_at: Some(moment(5)), ..aina.clone() };
    session.staff().save(&gone).await.unwrap();
    assert!(matches!(session.staff().save(&gone).await, Err(RepoError::VersionConflict)));
    assert_eq!(session.staff().all(place.id).await.unwrap()[0].archived_at, Some(moment(5)));

    let tablet = device("token-1");
    session.devices().insert(place.id, &tablet).await.unwrap();
    let twin = session.devices().insert(place.id, &device("token-1")).await;
    assert!(matches!(twin, Err(RepoError::Duplicate)));
    let until = Some((aina.id, moment(9_000)));
    session.devices().set_signed_in(tablet.id, until, moment(2)).await.unwrap();
    let found = session.devices().by_token(place.id, "token-1").await.unwrap().unwrap();
    assert_eq!((found.signed_in, found.last_used_at), (until, moment(2)));
    session.devices().sign_out_everywhere(place.id, aina.id).await.unwrap();
    assert_eq!(session.devices().all(place.id).await.unwrap()[0].signed_in, None);
    session.devices().revoke(place.id, tablet.id, moment(3)).await.unwrap();
    assert_eq!(session.devices().by_token(place.id, "token-1").await.unwrap(), None);
    test.drop().await;
}

#[tokio::test]
async fn a_pin_try_is_counted_once_even_when_two_arrive_together() {
    let test = TestDb::migrated().await;
    let session = test.db.session().await.unwrap();
    let (tablet, who) = (DeviceId::generate(), StaffId::generate());
    let none = session.staff().pin_attempts(tablet, who).await.unwrap();
    assert_eq!(none, PinAttempts::default());
    let one = none.with_try(moment(0));
    session.staff().save_pin_attempts(tablet, who, &one).await.unwrap();
    // The second request read the same starting point.
    let late = session.staff().save_pin_attempts(tablet, who, &one).await;
    assert!(matches!(late, Err(RepoError::VersionConflict)));
    let saved = session.staff().pin_attempts(tablet, who).await.unwrap();
    assert_eq!((saved.failures, saved.version), (1, 1));
    session.staff().save_pin_attempts(tablet, who, &saved.with_try(moment(0))).await.unwrap();
    let late = session.staff().save_pin_attempts(tablet, who, &saved.with_try(moment(0))).await;
    assert!(matches!(late, Err(RepoError::VersionConflict)));
    test.drop().await;
}

#[tokio::test]
async fn codes_and_approvals_work_once_and_not_too_late() {
    let test = TestDb::migrated().await;
    let place = OutletId::generate();
    let session = test.db.session().await.unwrap();
    let maker = StaffId::generate();
    for code in ["one", "two"] {
        session.devices().add_code(place, code, Some(maker), moment(1_000)).await.unwrap();
    }
    assert_eq!(session.devices().take_code(place, "one", moment(999)).await.unwrap(), Some(maker));
    for (code, now) in [("one", 999), ("two", 1_000), ("three", 1)] {
        let taken = session.devices().take_code(place, code, moment(now)).await;
        assert!(matches!(taken, Err(RepoError::NotFound)), "{code}");
    }

    let (ben, target) = (StaffId::generate(), Uuid::now_v7());
    let grant = ApprovalGrant {
        id: GrantId::generate(),
        action: ApprovalAction::VoidRound,
        target,
        amount: MoneySen::new(3540),
        requested_by: ben,
        approved_by: maker,
        expires_at: moment(60_000),
    };
    session.approvals().insert(place, &grant).await.unwrap();
    let take = async |target: Uuid, sen: i64, who: StaffId, now: i64| {
        let (id, action) = (grant.id, ApprovalAction::VoidRound);
        session.approvals().take(id, action, target, MoneySen::new(sen), who, moment(now)).await
    };
    assert!(take(Uuid::now_v7(), 3540, ben, 1).await.is_err());
    assert!(take(target, 3541, ben, 1).await.is_err());
    assert!(take(target, 3540, maker, 1).await.is_err());
    assert!(take(target, 3540, ben, 60_000).await.is_err());
    assert_eq!(take(target, 3540, ben, 59_999).await.unwrap(), maker);
    assert!(take(target, 3540, ben, 59_999).await.is_err());
    test.drop().await;
}

#[tokio::test]
async fn the_audit_log_reads_newest_first_in_pages() {
    let test = TestDb::migrated().await;
    let place = outlet("audit");
    save(&test.db, &place).await;
    let session = test.db.session().await.unwrap();
    let day = |d| BusinessDate::from_date(NaiveDate::from_ymd_opt(2026, 12, d).unwrap());
    for n in 0..5_i64 {
        let entry = AuditEntry {
            id: Uuid::now_v7(),
            actor: Some(StaffId::generate()),
            approver: None,
            device: None,
            action: AuditAction::DishEdited,
            target: format!("菜 {n} {}", "x".repeat(300)),
            before: Some(r#"{"name":"茶"}"#.into()),
            after: None,
            business_date: day(30),
            at: moment(n),
        };
        session.audit().append(place.id, &entry).await.unwrap();
    }
    let page = session.audit().page(place.id, day(30), None, 3).await.unwrap();
    let names: Vec<&str> = page.iter().map(|e| &e.target[..5]).collect();
    assert_eq!(names, ["菜 4", "菜 3", "菜 2"]);
    assert_eq!(page[0].before.as_deref(), Some(r#"{"name":"茶"}"#));
    let rest = session.audit().page(place.id, day(30), Some(page[2].id), 3).await.unwrap();
    assert_eq!(rest.len(), 2);
    assert!(session.audit().page(place.id, day(31), None, 3).await.unwrap().is_empty());
    test.drop().await;
}

fn table(zone: ZoneId, label: &str) -> DiningTable {
    DiningTable {
        id: TableId::generate(),
        zone,
        label: label.into(),
        qr_key: format!("key-{label}"),
        state: TableState::Vacant,
        archived_at: None,
        version: 1,
    }
}

/// A zone with tables 4, 5 and 6.
async fn floor(db: &Database, cafe: OutletId) -> Vec<DiningTable> {
    let zone =
        Zone { id: ZoneId::generate(), name: "Indoor".into(), archived_at: None, version: 1 };
    let session = db.session().await.unwrap();
    session.tables().insert_zone(cafe, &zone).await.unwrap();
    assert_eq!(session.tables().zones(cafe).await.unwrap(), std::slice::from_ref(&zone));
    let tables: Vec<DiningTable> = ["4", "5", "6"].map(|label| table(zone.id, label)).into();
    for table in &tables {
        session.tables().insert_table(cafe, table).await.unwrap();
    }
    assert_eq!(session.tables().tables(cafe).await.unwrap(), tables, "in the order they came");
    tables
}

fn guest(session: SessionId, number: i32) -> Guest {
    Guest {
        id: GuestId::generate(),
        session,
        token_hash: format!("token-{session:?}-{number}").chars().rev().take(64).collect(),
        number,
        nickname: "小美".into(),
    }
}

fn wanted(guest: GuestId, dish: &Dish, ms: i64) -> BasketLine {
    BasketLine {
        id: Uuid::now_v7(),
        guest,
        dish: dish.id,
        quantity: 2,
        wanted: Selection {
            size: Some(dish.details.sizes[1].id),
            options: vec![ChoiceId::generate()],
            parts: vec![dish.id],
        },
        note: "Less spicy".into(),
        from_ai: true,
        added_at: moment(ms),
    }
}

#[tokio::test]
async fn a_table_has_one_open_visit_at_a_time() {
    let test = TestDb::migrated().await;
    let (cafe, _) = cafe(&test.db).await;
    let tables = floor(&test.db, cafe).await;
    let session = test.db.session().await.unwrap();
    let visits = session.visits();
    let mut first = Visit::at_table(&tables[0], day(30), moment(0));
    visits.insert(cafe, &first).await.unwrap();
    assert_eq!(visits.find(cafe, first.id).await.unwrap().as_ref(), Some(&first));
    assert_eq!(visits.at_table(tables[0].id).await.unwrap(), Some(first.id));
    let second = Visit::at_table(&tables[0], day(30), moment(1));
    let tx = test.db.begin().await.unwrap();
    assert!(matches!(tx.visits().insert(cafe, &second).await, Err(RepoError::Duplicate)));
    drop(tx);

    // Closed, the table is free, and both visits stay in the history.
    assert!(visits.lock(first.id).await.unwrap());
    first.close(0, moment(2)).unwrap();
    visits.save(&first, moment(2)).await.unwrap();
    assert!(!visits.lock(first.id).await.unwrap(), "closed visits can't change");
    let second = Visit::at_table(&tables[0], day(30), moment(3));
    visits.insert(cafe, &second).await.unwrap();
    assert_eq!(visits.active(cafe).await.unwrap(), std::slice::from_ref(&second));
    let old = visits.find(cafe, first.id).await.unwrap().unwrap();
    assert_eq!(
        (old.status, old.closed_at, old.version),
        (SessionStatus::Closed, Some(moment(2)), 2)
    );

    // Two takeaways: no table, so nothing to clash with.
    for _ in 0..2 {
        let bag = Visit::takeaway("", day(30), moment(4)).unwrap();
        visits.insert(cafe, &bag).await.unwrap();
    }
    assert_eq!(visits.active(cafe).await.unwrap().len(), 3);
    drop(session);
    test.drop().await;
}

#[tokio::test]
async fn a_merge_moves_everything() {
    let test = TestDb::migrated().await;
    let (cafe, dish) = cafe(&test.db).await;
    let tables = floor(&test.db, cafe).await;
    let tx = test.db.begin().await.unwrap();
    let mut four = Visit::at_table(&tables[0], day(30), moment(0));
    let mut five = Visit::at_table(&tables[1], day(30), moment(1));
    let round = new_round(&dish, 1, day(30));
    for visit in [&four, &five] {
        tx.visits().insert(cafe, visit).await.unwrap();
    }
    let mei = guest(five.id, 1);
    tx.visits().add_guest(&mei).await.unwrap();
    let line = wanted(mei.id, &dish, 5);
    tx.visits().add_line(five.id, &line).await.unwrap();
    let round = OrderRound { session: Some(five.id), table_label: "5".into(), ..round };
    tx.rounds().insert(cafe, &round).await.unwrap();

    four.absorb(&mut five, &tables, false, moment(9)).unwrap();
    tx.visits().save(&five, moment(9)).await.unwrap();
    tx.visits().save(&four, moment(9)).await.unwrap();
    tx.visits().save_guest(&Guest { session: four.id, number: 2, ..mei.clone() }).await.unwrap();
    tx.visits().hand_over(five.id, four.id).await.unwrap();
    tx.rounds().hand_over(five.id, &four).await.unwrap();
    tx.commit().await.unwrap();

    let session = test.db.session().await.unwrap();
    let visits = session.visits();
    let both = visits.find(cafe, four.id).await.unwrap().unwrap();
    assert_eq!((both.label.as_str(), &both.tables), ("4 + 5", &vec![tables[0].id, tables[1].id]));
    assert_eq!(visits.at_table(tables[1].id).await.unwrap(), Some(four.id));
    let gone = visits.find(cafe, five.id).await.unwrap().unwrap();
    assert_eq!((gone.status, gone.merged_into), (SessionStatus::Merged, Some(four.id)));
    let found = visits.guest_by_token(&mei.token_hash).await.unwrap().unwrap();
    assert_eq!((found.session, found.number, found.nickname), (four.id, 2, mei.nickname));
    assert_eq!(visits.basket(four.id).await.unwrap(), [line]);
    let moved = &session.rounds().by_sessions(&[four.id]).await.unwrap()[0];
    assert_eq!((moved.table_label.as_str(), moved.version), ("4 + 5", round.version + 1));
    drop(session);
    test.drop().await;
}

/// The heart of "two phones send at once". Whoever waits for the lock must
/// see what the other one did, on databases that keep old snapshots too.
#[tokio::test]
async fn whoever_waits_for_the_lock_reads_the_new_basket() {
    let test = TestDb::migrated().await;
    let (cafe, dish) = cafe(&test.db).await;
    let tables = floor(&test.db, cafe).await;
    let visit = Visit::at_table(&tables[0], day(30), moment(0));
    let mei = guest(visit.id, 1);
    let session = test.db.session().await.unwrap();
    session.visits().insert(cafe, &visit).await.unwrap();
    session.visits().add_guest(&mei).await.unwrap();
    session.visits().add_line(visit.id, &wanted(mei.id, &dish, 1)).await.unwrap();
    drop(session);

    let send = async || {
        application::retry::on_busy(|| async {
            let tx = test.db.begin().await?;
            assert!(tx.visits().lock(visit.id).await?);
            let ids: Vec<Uuid> = tx.visits().basket(visit.id).await?.iter().map(|l| l.id).collect();
            tokio::time::sleep(std::time::Duration::from_millis(5)).await;
            tx.visits().remove_lines(&ids).await?;
            tx.commit().await?;
            Ok::<_, RepoError>(ids.len())
        })
        .await
        .unwrap()
    };
    let sent = futures::future::join_all((0..6).map(|_| send())).await;
    assert_eq!(sent.iter().sum::<usize>(), 1, "one phone found the line: {sent:?}");
    test.drop().await;
}

#[tokio::test]
async fn service_requests_wait_until_somebody_answers() {
    let test = TestDb::migrated().await;
    let (cafe, _) = cafe(&test.db).await;
    let tables = floor(&test.db, cafe).await;
    let session = test.db.session().await.unwrap();
    let (visits, visit) = (session.visits(), Visit::at_table(&tables[0], day(30), moment(0)));
    visits.insert(cafe, &visit).await.unwrap();
    let ask = |kind, earlier, ms| ServiceRequest::ask(visit.id, kind, earlier, moment(ms));
    let Asked::New(water) = ask(RequestKind::Water, None, 0) else { panic!() };
    let Asked::New(bill) = ask(RequestKind::Bill, None, 10) else { panic!() };
    for request in [&bill, &water] {
        visits.add_request(cafe, request).await.unwrap();
    }
    assert_eq!(visits.waiting_requests(cafe).await.unwrap(), [water.clone(), bill.clone()]);
    let latest = visits.latest_request(visit.id, RequestKind::Water).await.unwrap();
    let Asked::Again(again) = ask(RequestKind::Water, latest, 150_000) else { panic!() };
    visits.ring_again(&again).await.unwrap();
    let ben = StaffId::generate();
    assert_eq!(visits.acknowledge(cafe, bill.id, ben, moment(20)).await.unwrap(), visit.id);
    let twice = visits.acknowledge(cafe, bill.id, ben, moment(21)).await;
    assert!(matches!(twice, Err(RepoError::NotFound)));
    assert_eq!(visits.waiting_requests(cafe).await.unwrap(), [again]);
    assert_eq!(visits.requests_since(visit.id, moment(100_000)).await.unwrap().len(), 1);
    visits.acknowledge_all(visit.id, ben, moment(30)).await.unwrap();
    assert!(visits.waiting_requests(cafe).await.unwrap().is_empty());
    drop(session);
    test.drop().await;
}

#[tokio::test]
async fn tables_can_be_renamed_and_put_away() {
    let test = TestDb::migrated().await;
    let (cafe, _) = cafe(&test.db).await;
    let mut tables = floor(&test.db, cafe).await;
    let session = test.db.session().await.unwrap();
    let repo = session.tables();
    let four = DiningTable { label: "庭院 4".into(), qr_key: "new".into(), ..tables[0].clone() };
    repo.save_table(&four).await.unwrap();
    assert!(matches!(repo.save_table(&four).await, Err(RepoError::VersionConflict)));
    assert!(repo.table_by_key(cafe, "key-4").await.unwrap().is_none(), "the old print");
    repo.set_state(&[four.id], TableState::Reserved).await.unwrap();
    let found = repo.table_by_key(cafe, "new").await.unwrap().unwrap();
    assert_eq!(
        (found.label.as_str(), found.state, found.version),
        ("庭院 4", TableState::Reserved, 2)
    );
    let gone = DiningTable { archived_at: Some(moment(1)), ..found };
    repo.save_table(&gone).await.unwrap();
    assert_eq!(repo.tables(cafe).await.unwrap(), tables.split_off(1));
    drop(session);
    test.drop().await;
}

async fn station(db: &Database, cafe: OutletId, name: &str) -> Station {
    let station =
        Station { id: StationId::generate(), name: name.into(), archived_at: None, version: 1 };
    let session = db.session().await.unwrap();
    session.kitchen().insert_station(cafe, &station).await.unwrap();
    station
}

#[tokio::test]
async fn options_and_stations_belong_to_a_dish_until_they_are_removed() {
    let test = TestDb::migrated().await;
    let (cafe, dish) = cafe(&test.db).await;
    let bar = station(&test.db, cafe, "Bar").await;
    let group = OptionGroup {
        id: GroupId::generate(),
        name: "Choose your egg".into(),
        name_in: names("Pilih telur", "选择鸡蛋"),
        min: 1,
        max: 2,
        choices: vec![choice("Soft", 0), choice("Hard", 150)],
        version: 1,
    };
    let session = test.db.session().await.unwrap();
    let menu = session.menu();
    menu.insert_group(cafe, &group).await.unwrap();
    let mut draft = dish.details.clone();
    draft.groups = vec![group.id];
    draft.station = Some(bar.id);
    draft.sizes = vec![];
    menu.save_dish(&dish.with(draft).unwrap()).await.unwrap();
    let found = menu.find_dish(cafe, dish.id).await.unwrap().unwrap();
    assert_eq!(found.groups, std::slice::from_ref(&group));
    assert_eq!(found.details.station, Some(bar.id));

    let dearer = OptionGroup { max: 1, name: "Egg".into(), ..group.clone() };
    menu.save_group(&dearer).await.unwrap();
    assert!(matches!(menu.save_group(&dearer).await, Err(RepoError::VersionConflict)));
    let found = menu.dishes(cafe).await.unwrap().remove(0);
    assert_eq!(found.groups, [OptionGroup { version: 2, ..dearer }]);

    menu.archive_group(cafe, group.id).await.unwrap();
    menu.leave_station(cafe, bar.id).await.unwrap();
    let gone = Station { archived_at: Some(moment(1)), ..bar };
    session.kitchen().save_station(&gone).await.unwrap();
    let found = menu.find_dish(cafe, dish.id).await.unwrap().unwrap();
    assert!(found.groups.is_empty() && found.details.groups.is_empty());
    assert_eq!(found.details.station, None);
    assert!(session.kitchen().stations(cafe).await.unwrap().is_empty());
    drop(session);
    test.drop().await;
}

#[tokio::test]
async fn last_portions() {
    let test = TestDb::migrated().await;
    let (cafe, dish) = cafe(&test.db).await;
    let session = test.db.session().await.unwrap();
    let left = async || session.menu().portions(cafe, day(30)).await.unwrap();
    session.menu().set_portions(cafe, dish.id, day(30), Some(9)).await.unwrap();
    session.menu().set_portions(cafe, dish.id, day(30), Some(5)).await.unwrap();
    session.menu().set_portions(cafe, dish.id, day(31), Some(80)).await.unwrap();
    assert_eq!(left().await, [(dish.id, 5)]);

    let take = || async {
        application::retry::on_busy(|| async {
            let tx = test.db.begin().await?;
            // As an order does: it looks first, then takes.
            tx.menu().portions(cafe, day(30)).await?;
            let taken = tx.menu().take_portions(dish.id, day(30), 1).await?;
            tx.commit().await?;
            Ok::<bool, RepoError>(taken)
        })
        .await
        .unwrap()
    };
    let taken = futures::future::join_all((0..20).map(|_| take())).await;
    assert_eq!(taken.iter().filter(|taken| **taken).count(), 5);
    assert_eq!(left().await, [(dish.id, 0)]);

    session.menu().return_portions(dish.id, day(30), 2).await.unwrap();
    assert!(!session.menu().take_portions(dish.id, day(30), 3).await.unwrap());
    session.menu().set_portions(cafe, dish.id, day(30), None).await.unwrap();
    session.menu().return_portions(dish.id, day(30), 2).await.unwrap();
    assert!(left().await.is_empty(), "nobody counts them any more");
    drop(session);
    test.drop().await;
}

#[tokio::test]
async fn tickets_read_back_identical_and_leave_the_screen_when_done() {
    let test = TestDb::migrated().await;
    let (cafe, dish) = cafe(&test.db).await;
    let mut round = new_round(&dish, 1, day(30));
    let session = test.db.session().await.unwrap();
    session.rounds().insert(cafe, &round).await.unwrap();
    round.accept(true, moment(5)).unwrap();
    let settings = OutletSettings::default();
    let work = domain::kitchen::work_for(&round, std::slice::from_ref(&dish), &settings);
    let new = Ticket::follow(&round, &[], work, true, moment(5));
    let kitchen = session.kitchen();
    kitchen.put_tickets(cafe, &new).await.unwrap();
    let saved = Ticket { version: 1, ..new[0].clone() };
    assert_eq!(saved.lines[0].details, ["Small"]);
    let open = async || kitchen.open_tickets(cafe, moment(0)).await.unwrap();
    assert_eq!(open().await, std::slice::from_ref(&saved));
    assert!(kitchen.open_tickets(cafe, moment(6)).await.unwrap().is_empty(), "too old");
    assert_eq!(kitchen.tickets_of(&[round.id]).await.unwrap(), std::slice::from_ref(&saved));

    let mut done = saved.clone();
    done.complete(moment(9)).unwrap();
    kitchen.put_tickets(cafe, &[done.clone()]).await.unwrap();
    let late = kitchen.put_tickets(cafe, &[done.clone()]).await;
    assert!(matches!(late, Err(RepoError::VersionConflict)), "{late:?}");
    assert_eq!(kitchen.ticket(cafe, done.id).await.unwrap(), Some(Ticket { version: 2, ..done }));
    assert!(open().await.is_empty());

    assert!(session.rounds().lock(cafe, round.id).await.unwrap());
    let found = session.rounds().by_ids(cafe, &[round.id]).await.unwrap();
    assert_eq!(found[0].version, 2);
    drop(session);
    test.drop().await;
}

fn print_job(printer: PrinterId, ticket: TicketId, at: DateTime<Utc>) -> PrintJob {
    PrintJob {
        id: JobId::generate(),
        printer,
        kind: SlipKind::Order,
        round: RoundId::generate(),
        ticket,
        station: Some(StationId::generate()),
        label: "#12 · 桌 4".into(),
        body: r#"{"format":1,"name":"仁当鸡"}"#.into(),
        is_copy: false,
        is_duplicate: false,
        is_backup: false,
        status: JobStatus::Queued,
        trouble: None,
        claimed_until: None,
        handled_at: None,
        created_at: at,
        version: 1,
    }
}

/// A print program with one printer, which serves the kitchen.
async fn program(db: &Database, cafe: OutletId, token: &str) -> (PrintAgent, Printer) {
    let session = db.session().await.unwrap();
    let agent = PrintAgent {
        id: AgentId::generate(),
        name: "Counter computer".into(),
        token_hash: token.repeat(64),
        program: String::new(),
        ticket_format: 0,
        last_seen_at: moment(0),
        revoked_at: None,
        created_at: moment(0),
    };
    session.printing().insert_agent(cafe, &agent).await.unwrap();
    let id = PrinterId::generate();
    let printer = Printer::new(id, agent.id, "厨房", 576, PrinterStatus::Unknown).unwrap();
    session.printing().insert_printer(cafe, &printer).await.unwrap();
    session.printing().set_route(cafe, Purpose::Kitchen, Some(id)).await.unwrap();
    (agent, printer)
}

/// Both programs saw the same job. One prints it.
#[tokio::test]
async fn claim_once() {
    let test = TestDb::migrated().await;
    let (cafe, _) = cafe(&test.db).await;
    let (_, printer) = program(&test.db, cafe, "a").await;
    let job = print_job(printer.id, TicketId::generate(), moment(1));
    let session = test.db.session().await.unwrap();
    let printing = session.printing();
    printing.insert_jobs(cafe, std::slice::from_ref(&job)).await.unwrap();
    assert_eq!(printing.job(cafe, job.id).await.unwrap(), Some(job.clone()));

    let claims = (0..8).map(|_| async {
        let session = test.db.session().await.unwrap();
        session.printing().claim_job(job.id, 1, moment(2), moment(3)).await
    });
    let results = futures::future::join_all(claims).await;
    assert_eq!(results.iter().filter(|r| r.is_ok()).count(), 1, "{results:?}");
    let lost = results.iter().filter(|r| matches!(r, Err(RepoError::VersionConflict)));
    assert_eq!(lost.count(), 7, "{results:?}");

    // Nobody else gets it until the claim has run out.
    let waiting =
        async |now| printing.waiting_jobs(&[printer.id], moment(0), now).await.unwrap().len();
    assert_eq!(waiting(moment(2)).await, 0);
    assert!(printing.claim_job(job.id, 2, moment(2), moment(3)).await.is_err());
    assert_eq!(waiting(moment(4)).await, 1);
    printing.claim_job(job.id, 2, moment(4), moment(5)).await.unwrap();

    let mut done = printing.job(cafe, job.id).await.unwrap().unwrap();
    assert_eq!((done.status, done.version), (JobStatus::Claimed, 3));
    done.finish(PrintOutcome::Failed, Some(PrinterStatus::PaperOut), &Routes::default(), moment(5));
    printing.save_job(&done).await.unwrap();
    assert!(matches!(printing.save_job(&done).await, Err(RepoError::VersionConflict)));
    let listed = printing.unhandled_jobs(cafe, moment(0)).await.unwrap();
    assert_eq!(listed, [PrintJob { version: 4, ..done }]);
    drop(session);
    test.drop().await;
}

#[tokio::test]
async fn old_slips_expire_and_changed_ones_are_taken_back() {
    let test = TestDb::migrated().await;
    let (cafe, _) = cafe(&test.db).await;
    let (_, printer) = program(&test.db, cafe, "a").await;
    let session = test.db.session().await.unwrap();
    let printing = session.printing();
    let (old, new) = (TicketId::generate(), TicketId::generate());
    let change = PrintJob { kind: SlipKind::Change, ..print_job(printer.id, new, moment(6)) };
    let jobs =
        [print_job(printer.id, old, moment(1)), print_job(printer.id, new, moment(5)), change];
    printing.insert_jobs(cafe, &jobs).await.unwrap();
    assert_eq!(printing.expire_jobs(&[printer.id], moment(3)).await.unwrap(), 1);
    assert_eq!(printing.expire_jobs(&[printer.id], moment(3)).await.unwrap(), 0);
    let waiting = printing.waiting_jobs(&[printer.id], moment(0), moment(7)).await.unwrap();
    assert_eq!(waiting.iter().map(|job| job.id).collect::<Vec<_>>(), [jobs[1].id, jobs[2].id]);

    assert!(printing.cancel_unprinted(new, moment(8)).await.unwrap());
    assert!(!printing.cancel_unprinted(new, moment(8)).await.unwrap());
    // Also one that waited too long: it isn't on paper either.
    assert!(printing.cancel_unprinted(old, moment(8)).await.unwrap());
    let left = printing.unhandled_jobs(cafe, moment(0)).await.unwrap();
    assert_eq!(left.iter().map(|job| job.id).collect::<Vec<_>>(), [jobs[2].id]);
    drop(session);
    test.drop().await;
}

#[tokio::test]
async fn a_disconnected_program_takes_its_printers_routes_and_jobs_along() {
    let test = TestDb::migrated().await;
    let (cafe, _) = cafe(&test.db).await;
    let (agent, printer) = program(&test.db, cafe, "a").await;
    let (_, other) = program(&test.db, cafe, "b").await;
    let session = test.db.session().await.unwrap();
    let printing = session.printing();
    let routes = printing.routes(cafe).await.unwrap();
    assert_eq!(routes.0, [(Purpose::Kitchen, other.id)], "the newest wins");
    printing.set_route(cafe, Purpose::Backup, Some(printer.id)).await.unwrap();
    let job = print_job(printer.id, TicketId::generate(), moment(1));
    printing.insert_jobs(cafe, std::slice::from_ref(&job)).await.unwrap();

    printing.save_report(agent.id, "1.0.0", 1, moment(4)).await.unwrap();
    let busy = Printer { name: "Bar".into(), status: PrinterStatus::CoverOpen, ..printer.clone() };
    printing.save_printer(&busy).await.unwrap();
    let found = printing.agent_by_token(cafe, &agent.token_hash).await.unwrap().unwrap();
    assert_eq!((found.program.as_str(), found.last_seen_at), ("1.0.0", moment(4)));
    assert_eq!(printing.printers(cafe).await.unwrap(), [busy, other.clone()]);

    printing.revoke_agent(cafe, agent.id, moment(5)).await.unwrap();
    assert!(matches!(
        printing.revoke_agent(cafe, agent.id, moment(5)).await,
        Err(RepoError::NotFound)
    ));
    assert_eq!(printing.agent_by_token(cafe, &agent.token_hash).await.unwrap(), None);
    assert_eq!(printing.agents(cafe).await.unwrap().len(), 1);
    assert_eq!(printing.printers(cafe).await.unwrap(), [other]);
    assert_eq!(printing.routes(cafe).await.unwrap().0.len(), 1);
    let job = printing.job(cafe, job.id).await.unwrap().unwrap();
    assert_eq!((job.status, job.handled_at), (JobStatus::Failed, None));
    drop(session);
    test.drop().await;
}

#[tokio::test]
async fn saving_the_outlet_leaves_the_menu_and_busy_mode_alone() {
    let test = TestDb::migrated().await;
    let cafe = outlet("cafe");
    save(&test.db, &cafe).await;
    let session = test.db.session().await.unwrap();
    session.menu().bump_version(cafe.id).await.unwrap();
    let busy = Service::set(ServiceMode::Busy, 15, 60, moment(0)).unwrap();
    session.outlets().set_service(cafe.id, busy).await.unwrap();
    // Someone saves the settings page that was open all along.
    session.outlets().update(&cafe).await.unwrap();
    let found = load(&test.db, "cafe").await.unwrap();
    assert_eq!((found.menu_version, found.service), (cafe.menu_version + 1, busy));
    drop(session);
    test.drop().await;
}
