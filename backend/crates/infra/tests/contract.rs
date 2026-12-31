//! One suite, run against whichever database `CONTRACT_DATABASE_URL` names.
//! Without it, SQLite in a temporary file. CI runs it once per database.
//!
//! Each test gets its own empty database, so tests can run in parallel.

use application::{RetryRecord, SuggestionStage, UnitOfWork};
use chrono::{DateTime, NaiveDate, TimeZone, Utc};
use domain::{
    ApprovalAction, ApprovalGrant, AuditAction, AuditEntry, BasisPoints, BusinessDate, Category,
    CategoryId, Channel, DayEndHour, Device, DeviceId, Dish, DishDraft, DishId, DomainEvent,
    EventEnvelope, GrantId, HalalStatus, LineEdit, MoneySen, Mood, NewRound, OrderLine, OrderRound,
    OrderSource, Outlet, OutletCode, OutletId, OutletName, OutletSettings, Payment, PaymentId,
    PinAttempts, RepoError, Role, RoundStatus, StaffId, StaffMember, TaxClass,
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

/// An outlet with one category and one dish that uses every column.
async fn cafe(db: &Database) -> (OutletId, Dish) {
    let cafe = outlet("cafe");
    save(db, &cafe).await;
    let category = Category { id: CategoryId::generate(), name: "Mains".into(), position: 0 };
    let draft = DishDraft {
        category: category.id,
        name: "Nasi Lemak 椰浆饭".into(),
        description: "x".repeat(1_000),
        price: MoneySen::new(1890),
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
    let line = OrderLine::from_dish(dish, 2, "No egg 不要蛋").unwrap();
    let new = NewRound {
        number,
        business_date: on,
        table_label: "4".into(),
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
    draft.price = MoneySen::new(1990);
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
                LineEdit::Swap { line, dish: &dish, quantity: 1, note: String::new() },
                LineEdit::Add { dish: &dish, quantity: 3, note: "Added by counter".into() },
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

    let mine = session.rounds().by_guest(cafe, &"a".repeat(64), day(30)).await.unwrap();
    assert_eq!(numbers(mine), [4, 3]);
    assert!(session.rounds().by_guest(cafe, "someone else", day(30)).await.unwrap().is_empty());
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

#[tokio::test]
async fn payment_totals_are_exact() {
    let test = TestDb::migrated().await;
    let (cafe, _) = cafe(&test.db).await;
    let session = test.db.session().await.unwrap();
    for sen in [self_check::LARGEST_TESTED_AMOUNT.sen(), 1] {
        let payment = Payment {
            id: PaymentId::generate(),
            round: None,
            method: "legacy_unknown".into(),
            amount: MoneySen::new(sen),
            business_date: day(30),
            created_at: moment(0),
        };
        session.payments().insert(cafe, &payment).await.unwrap();
    }
    let total = session.payments().total_for_method(cafe, "legacy_unknown").await.unwrap();
    assert_eq!(total.sen(), self_check::LARGEST_TESTED_AMOUNT.sen() + 1);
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
