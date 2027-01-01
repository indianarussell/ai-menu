//! Maintenance commands. They read the same variables as the server.

mod demo;
mod import;
mod legacy;

use std::{error::Error, process::ExitCode};

use application::{PinHasher, UnitOfWork, staff, tables};
use chrono::Utc;
use clap::{Parser, Subcommand};
use domain::{
    AuditAction, AuditEntry, DayEndHour, Outlet, OutletId, OutletName, Pin, Service, StaffMember,
};
use infra::{Config, Database, pins::Argon2Pins, self_check};
use rand::Rng;
use uuid::Uuid;

#[derive(Parser)]
#[command(about = "Maintenance commands for the Kopi & Hearth POS")]
struct Cli {
    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand)]
enum Command {
    /// Create or update the tables in DATABASE_URL
    Migrate {
        /// Undo this many migrations instead. Deletes the data in those tables
        #[arg(long, value_name = "STEPS")]
        down: Option<u32>,
    },
    /// List migrations that have not been applied
    Status,
    /// Save the outlet named by OUTLET_CODE, once per database
    OutletInit {
        #[arg(long)]
        name: String,
        /// Local hour at which the trading day ends, 0 to 11
        #[arg(long, default_value_t = 0)]
        day_end_hour: u8,
    },
    /// Make a code that registers a staff device, for the first one or when
    /// all of them are lost. It works once, for an hour
    SetupCode {
        /// Print only the code, for scripts
        #[arg(long)]
        quiet: bool,
    },
    /// Give someone a new random PIN, for an owner who forgot theirs
    ResetPin {
        /// Their name, as written in the staff list
        #[arg(long)]
        name: String,
    },
    /// Fill an empty menu with the 15 sample dishes, and add 12 tables
    SeedDemo,
    /// Copy the menu and orders from the old system into an empty menu
    ImportLegacy {
        /// The old database, such as sqlite:///full/path/dev.sqlite3
        #[arg(long, value_name = "URL")]
        from: String,
        /// Read and check everything, but save nothing
        #[arg(long)]
        dry_run: bool,
    },
    /// Run parallel transactions to judge a database or connection pooler
    CheckDb {
        #[arg(long, default_value_t = 40)]
        tasks: usize,
    },
}

#[tokio::main]
async fn main() -> ExitCode {
    match run().await {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("Error: {error}");
            ExitCode::FAILURE
        }
    }
}

async fn run() -> Result<(), Box<dyn Error>> {
    dotenvy::dotenv().ok();
    let cli = Cli::parse();
    let config = Config::from_env()?;
    let db = Database::connect(&config).await?;
    if !matches!(cli.command, Command::SetupCode { quiet: true }) {
        println!("Database: {}", config.dialect.name());
    }

    match cli.command {
        Command::Migrate { down: None } => {
            let pending = db.pending_migrations().await?;
            db.migrate_up().await?;
            println!("Applied {} migration(s).", pending.len());
        }
        Command::Migrate { down: Some(steps) } => {
            db.migrate_down(steps).await?;
            println!("Undid {steps} migration(s).");
        }
        Command::Status => {
            let pending = db.pending_migrations().await?;
            if pending.is_empty() {
                println!("Up to date.");
            }
            for name in pending {
                println!("Not applied: {name}");
            }
        }
        Command::OutletInit { name, day_end_hour } => {
            let outlet = Outlet {
                id: OutletId(Uuid::now_v7()),
                code: config.outlet_code.clone(),
                name: OutletName::new(&name)?,
                timezone: config.outlet_timezone,
                day_end: DayEndHour::new(day_end_hour)?,
                menu_version: 1,
                service: Service::NORMAL,
                created_at: Utc::now(),
                version: 1,
            };
            let session = db.session().await?;
            if session.outlets().find_by_code(&outlet.code).await?.is_some() {
                println!("Outlet {} is already saved. Nothing changed.", outlet.code.as_str());
                return Ok(());
            }
            session.outlets().insert(&outlet).await?;
            session.commit().await?;
            println!("Saved outlet {}.", outlet.code.as_str());
        }
        Command::SetupCode { quiet } => {
            let outlet = saved_outlet(&config, &db).await?;
            let (code, until) = staff::setup_code(&db, outlet.id, Utc::now()).await?;
            if quiet {
                println!("{}", code.shown());
            } else {
                let until = until.with_timezone(&outlet.timezone).format("%H:%M");
                println!("Code: {}", code.shown());
                println!(
                    "Open /staff on the new device and type it before {until}. It works once."
                );
            }
        }
        Command::ResetPin { name } => {
            let outlet = saved_outlet(&config, &db).await?;
            println!("New PIN for {name}: {}", reset_pin(&db, &outlet, &name).await?);
            println!("Change it after signing in.");
        }
        Command::SeedDemo => {
            let dishes: Vec<legacy::Dish> =
                serde_json::from_str(include_str!("../seed/menu.json"))?;
            let report = import::run(&config, &db, dishes, vec![], false).await?;
            println!("{report}");
            let outlet = saved_outlet(&config, &db).await?;
            demo::add_depth(&db, outlet.id).await?;
            tables::first_tables(&db, outlet.id, &[("Indoor", 1..=8), ("Outdoor", 9..=12)]).await?;
        }
        Command::ImportLegacy { from, dry_run } => {
            let (dishes, orders) = legacy::read(&from).await?;
            let report = import::run(&config, &db, dishes, orders, dry_run).await?;
            println!("{report}");
            if dry_run {
                println!("Dry run: nothing was saved.");
            }
        }
        Command::CheckDb { tasks } => {
            let report = self_check::parallel_transactions(&db, tasks).await?;
            println!(
                "{} of {} transactions failed in {} ms. Order numbers complete: {}.",
                report.failed.len(),
                report.tasks,
                report.elapsed_ms,
                if report.numbers_complete { "yes" } else { "no" },
            );
            if let Some(first) = report.failed.first() {
                println!("First error: {first}");
            }
            if !report.passed() {
                return Err("this database setup did not pass".into());
            }
        }
    }
    Ok(())
}

async fn saved_outlet(config: &Config, db: &Database) -> Result<Outlet, Box<dyn Error>> {
    let session = db.session().await?;
    let found = session.outlets().find_by_code(&config.outlet_code).await?;
    Ok(found.ok_or("no outlet yet: run outlet-init first")?)
}

async fn reset_pin(db: &Database, outlet: &Outlet, name: &str) -> Result<String, Box<dyn Error>> {
    let pin = loop {
        let digits = format!("{:06}", rand::rng().random_range(0..1_000_000));
        // Skips the ones that are too easy to guess.
        if let Ok(pin) = Pin::new(&digits) {
            break pin;
        }
    };
    let pin_hash = Argon2Pins.hash(&pin).await?;
    let now = Utc::now();
    let tx = db.begin().await?;
    let mut people = tx.staff().all(outlet.id).await?;
    people.retain(|p| p.archived_at.is_none() && p.name.eq_ignore_ascii_case(name.trim()));
    let [person] = people.as_slice() else {
        return Err(format!("{} people are called {name}", people.len()).into());
    };
    tx.staff().save(&StaffMember { pin_hash, ..person.clone() }).await?;
    tx.devices().sign_out_everywhere(outlet.id, person.id).await?;
    let entry = AuditEntry {
        id: Uuid::now_v7(),
        actor: None,
        approver: None,
        device: None,
        action: AuditAction::PinChanged,
        target: person.name.clone(),
        before: None,
        after: None,
        business_date: outlet.business_date(now),
        at: now,
    };
    tx.audit().append(outlet.id, &entry).await?;
    tx.commit().await?;
    Ok(pin.as_str().to_owned())
}
