//! One suite, run against whichever database `CONTRACT_DATABASE_URL` names.
//! Without it, SQLite in a temporary file. CI runs it once per database.
//!
//! Each test gets its own empty database, so tests can run in parallel.

use application::UnitOfWork;
use chrono::{DateTime, NaiveDate, TimeZone, Utc};
use domain::{
    BusinessDate, Channel, DayEndHour, DomainEvent, EventEnvelope, Outlet, OutletCode, OutletId,
    OutletName, RepoError,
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
    assert_eq!(test.db.pending_migrations().await.unwrap().len(), 1);
    test.db.migrate_up().await.unwrap();
    test.db.migrate_up().await.unwrap();
    assert!(test.db.pending_migrations().await.unwrap().is_empty());
    save(&test.db, &outlet("one")).await;

    test.db.migrate_down(1).await.unwrap();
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
