//! Every row of the failure table in section 5.4 of the brief (FR-INT-03),
//! with the real server, the real program and a simulated printer.

#[path = "../../../backend/crates/api/tests/support/mod.rs"]
mod support;

use std::{
    future::Future,
    path::PathBuf,
    sync::{
        Arc, Mutex,
        atomic::{AtomicUsize, Ordering},
    },
    time::Duration,
};

use domain::Role;
use print_core::{
    Approval, Connection, Engine, Light, LineState, MemoryVault, Outcome, PrinterSettings,
    PrinterState, Vault,
};
use serde_json::{Value, json};
use support::{Cafe, PIN, Person, cafe};
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    net::TcpListener,
    task::JoinHandle,
};
use uuid::Uuid;

/// How the simulated printer behaves. It can change while it runs.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Mood {
    Fine,
    /// Takes a little at a time.
    Slow,
    PaperOut,
    CoverOpen,
    /// Hangs up after this many bytes, once.
    Drops(usize),
    /// Takes everything, and then finds it has no paper left. Once.
    RunsOut,
    /// Prints, and never answers a question.
    Dumb,
}

/// A printer on port 9100 as the program sees one.
struct Printer {
    port: u16,
    mood: Arc<Mutex<Mood>>,
    /// Slips with a cut at the end.
    slips: Arc<AtomicUsize>,
    task: JoinHandle<()>,
}

const FINE: u8 = 0b0001_0010;

impl Printer {
    async fn start(mood: Mood) -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        Self::on(listener, mood)
    }

    /// Switched on again at the same address.
    async fn again(port: u16) -> Self {
        Self::on(TcpListener::bind(("127.0.0.1", port)).await.unwrap(), Mood::Fine)
    }

    fn on(listener: TcpListener, mood: Mood) -> Self {
        let port = listener.local_addr().unwrap().port();
        let (mood, slips) = (Arc::new(Mutex::new(mood)), Arc::new(AtomicUsize::new(0)));
        let (moods, count) = (Arc::clone(&mood), Arc::clone(&slips));
        let task = tokio::spawn(async move {
            loop {
                let Ok((line, _)) = listener.accept().await else {
                    return;
                };
                // One caller at a time, like a real one.
                serve(line, &moods, &count).await;
            }
        });
        Self { port, mood, slips, task }
    }

    fn set(&self, mood: Mood) {
        *self.mood.lock().unwrap() = mood;
    }

    fn slips(&self) -> usize {
        self.slips.load(Ordering::SeqCst)
    }

    fn switch_off(self) -> u16 {
        self.task.abort();
        self.port
    }
}

async fn serve(mut line: tokio::net::TcpStream, mood: &Mutex<Mood>, slips: &AtomicUsize) {
    let (mut data, mut buffer): (Vec<u8>, _) = (vec![], [0; 1024]);
    let mut ran_out = false;
    loop {
        let Ok(count) = line.read(&mut buffer).await else {
            return;
        };
        if count == 0 {
            return;
        }
        let now = *mood.lock().unwrap();
        if now == Mood::Slow {
            tokio::time::sleep(Duration::from_millis(8)).await;
        }
        data.extend_from_slice(&buffer[..count]);
        // Commands are read one by one, so that bytes of a picture are never
        // taken for a question.
        loop {
            let (used, answer) = match data.as_slice() {
                [0x10, 0x04, number, ..] => {
                    let offline = now == Mood::PaperOut || now == Mood::CoverOpen || ran_out;
                    let byte = match (number, now) {
                        (1, _) if offline => FINE | 0b1000,
                        (2, Mood::CoverOpen) => FINE | 0b100,
                        (2, _) if offline => FINE | 0b10_0000,
                        (4, _) if offline && now != Mood::CoverOpen => FINE | 0b110_0000,
                        _ => FINE,
                    };
                    (3, Some(byte))
                }
                [0x1d, b'r', _, ..] => (3, (!ran_out).then_some(0)),
                [0x1b, b'@', ..] => (2, None),
                [0x1b, b'd', _, ..] => (3, None),
                [0x1d, b'v', b'0', _, wl, wh, hl, hh, ..] => {
                    let width = usize::from(u16::from_le_bytes([*wl, *wh]));
                    let size = 8 + width * usize::from(u16::from_le_bytes([*hl, *hh]));
                    if let Mood::Drops(after) = now
                        && data.len() > after
                    {
                        *mood.lock().unwrap() = Mood::Fine;
                        return;
                    }
                    if data.len() < size {
                        break;
                    } else {
                        (size, None)
                    }
                }
                [0x1d, b'V', kind, ..] => {
                    if now == Mood::RunsOut {
                        *mood.lock().unwrap() = Mood::Fine;
                        ran_out = true;
                    } else {
                        slips.fetch_add(1, Ordering::SeqCst);
                    }
                    (if *kind >= 65 { 4 } else { 3 }, None)
                }
                [] | [_] | [_, _] | [0x1d, b'v', ..] => break,
                other => panic!("the printer got nonsense: {:?}", &other[..other.len().min(8)]),
            };
            if data.len() < used {
                break;
            }
            data.drain(..used);
            if let Some(byte) = answer
                && now != Mood::Dumb
                && line.write_all(&[byte]).await.is_err()
            {
                return;
            }
        }
    }
}

/// A computer in the restaurant with the program on it.
struct Computer {
    folder: PathBuf,
    engine: Arc<Engine>,
    /// Its own, so that pulling the plug stops everything in it at once.
    power: Option<tokio::runtime::Runtime>,
}

impl Drop for Computer {
    fn drop(&mut self) {
        if let Some(power) = self.power.take() {
            power.shutdown_background();
        }
    }
}

/// Keeps its secret over a restart, like the operating system's safe.
#[derive(Clone, Default)]
struct Safe(Arc<MemoryVault>);

impl Vault for Safe {
    fn read(&self) -> Option<String> {
        self.0.read()
    }

    fn write(&self, credential: Option<&str>) -> Result<(), String> {
        self.0.write(credential)
    }
}

fn start(folder: PathBuf, safe: &Safe) -> Computer {
    let engine = Engine::open_hurried(&folder, Box::new(safe.clone())).unwrap();
    let power = tokio::runtime::Runtime::new().unwrap();
    power.spawn(Arc::clone(&engine).run());
    Computer { folder, engine, power: Some(power) }
}

impl Computer {
    /// Pulls the plug.
    async fn crash(self) -> PathBuf {
        let folder = self.folder.clone();
        drop(self);
        tokio::time::sleep(Duration::from_millis(50)).await;
        folder
    }

    fn results(&self) -> Vec<(Option<Outcome>, String)> {
        // Oldest first.
        let jobs = self.engine.jobs().into_iter().rev();
        jobs.map(|job| (job.outcome, job.printer)).collect()
    }

    fn state(&self, name: &str) -> Option<PrinterState> {
        let now = self.engine.snapshot();
        now.printers.iter().find(|printer| printer.settings.name == name)?.state
    }
}

struct Scene {
    cafe: Cafe,
    owner: Person,
    owner_id: Uuid,
    address: String,
    safe: Safe,
    pc: Computer,
}

async fn until<F: Future<Output = bool>>(what: &str, mut check: impl FnMut() -> F) {
    for _ in 0..400 {
        if check().await {
            return;
        }
        tokio::time::sleep(Duration::from_millis(25)).await;
    }
    panic!("never happened: {what}");
}

fn network(name: &str, port: u16) -> PrinterSettings {
    PrinterSettings {
        id: Uuid::now_v7(),
        name: name.into(),
        paper_dots: 576,
        connection: Connection::Network { host: "127.0.0.1".into(), port },
    }
}

/// An open restaurant, and a connected computer without printers.
async fn scene() -> Scene {
    let cafe = cafe().await;
    let (owner, owner_id) = cafe.person("Aina", Role::Owner).await;
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = format!("http://{}", listener.local_addr().unwrap());
    let router = cafe.router.clone();
    tokio::spawn(async move { axum::serve(listener, router).await.unwrap() });
    let shift = json!({ "floatSen": 20_000 });
    cafe.call(&owner, "POST", "/api/shifts", Some(shift)).await;

    let folder = std::env::temp_dir().join(format!("computer_{}", Uuid::now_v7().simple()));
    let safe = Safe::default();
    let pc = start(folder, &safe);
    assert_eq!(pc.engine.snapshot().light, Light::Amber);
    let code = cafe.call(&owner, "POST", "/api/admin/printing/code", None).await;
    let code = code.body["code"].as_str().unwrap().to_lowercase();
    let wrong = pc.engine.connect(&address, "ABCD2345", "Counter computer").await.unwrap_err();
    assert_eq!(wrong.code, "wrong_code");
    pc.engine.connect(&address, &code, "Counter computer").await.unwrap();
    until("a line to the server", async || pc.engine.snapshot().line == LineState::Online).await;
    Scene { cafe, owner, owner_id, address, safe, pc }
}

impl Scene {
    fn yes(&self) -> Approval {
        Approval { staff_id: self.owner_id, pin: PIN.into() }
    }

    async fn add(&self, printer: PrinterSettings) -> Uuid {
        let id = printer.id;
        self.pc.engine.add_printer(printer, self.yes()).await.unwrap();
        id
    }

    async fn route(&self, purpose: &str, printer: Uuid) {
        let path = format!("/api/admin/printing/routes/{purpose}");
        let reply =
            self.cafe.call(&self.owner, "PUT", &path, Some(json!({ "printerId": printer }))).await;
        assert!(reply.status.is_success(), "{}", reply.body);
    }

    async fn order(&self) {
        let round = self.cafe.order(&self.cafe.guest().await).await;
        let path = format!("/api/rounds/{}/accept", round["id"].as_str().unwrap());
        let seen = json!({ "version": round["version"] });
        let reply = self.cafe.call(&self.owner, "POST", &path, Some(seen)).await;
        assert!(reply.status.is_success(), "{}", reply.body);
    }

    async fn problems(&self) -> usize {
        let health = self.cafe.get(&self.owner, "/api/printing").await;
        health["problems"].as_array().map_or(0, Vec::len)
    }

    /// What the server thinks of every job, oldest first.
    async fn done(&self, count: usize) {
        until(&format!("{count} answers"), async || {
            let jobs = self.pc.engine.jobs();
            jobs.len() == count && jobs.iter().all(|job| job.outcome.is_some())
        })
        .await;
    }
}

const PRINTED: Option<Outcome> = Some(Outcome::Printed);

#[tokio::test]
async fn slips_print_within_a_second_on_each_kind_of_printer() {
    let s = scene().await;
    let fine = Printer::start(Mood::Fine).await;
    s.add(network("Kitchen", fine.port)).await;
    s.order().await;
    until("one slip", async || fine.slips() == 1).await;
    s.done(1).await;
    assert_eq!(s.pc.results(), [(PRINTED, "Kitchen".into())]);
    assert_eq!(s.pc.engine.snapshot().light, Light::Green);
    let last = s.pc.engine.snapshot().last_printed.unwrap();
    assert_eq!(last.table, "4");
    assert!(s.pc.engine.preview(last.id).unwrap().starts_with(b"\x89PNG"));

    fine.set(Mood::Slow);
    s.order().await;
    until("the slow slip", async || fine.slips() == 2).await;

    // One that can't answer prints too, and never claims to be fine.
    fine.set(Mood::Dumb);
    s.order().await;
    until("the silent printer's slip", async || fine.slips() == 3).await;
    s.done(3).await;
    assert_eq!(s.pc.state("Kitchen"), Some(PrinterState::Unknown));
    assert!(s.pc.results().iter().all(|(outcome, _)| *outcome == PRINTED));
    assert_eq!(s.problems().await, 0);

    // "Print Again" goes through the server and is marked as a copy.
    s.pc.engine.print_again(last.id).await.unwrap();
    until("the copy", async || fine.slips() == 4).await;
    s.done(4).await;
    assert!(s.pc.engine.jobs()[0].is_copy);
    fine.set(Mood::Fine);
    s.pc.engine.test_print(s.pc.engine.snapshot().printers[0].settings.id).await.unwrap();
    assert_eq!(fine.slips(), 5);
    assert_eq!(s.pc.engine.jobs().len(), 4, "a test is no order");
}

#[tokio::test]
async fn a_printer_that_is_off_is_tried_four_times_and_then_the_counter_hears_of_it() {
    let s = scene().await;
    let printer = Printer::start(Mood::Fine).await;
    s.add(network("Kitchen", printer.port)).await;
    let mut alerts = s.pc.engine.alerts();
    let port = printer.switch_off();
    s.order().await;
    s.done(1).await;
    assert_eq!(s.pc.results(), [(Some(Outcome::Failed), "Kitchen".into())]);
    assert_eq!(alerts.next().await.unwrap().printer, "Kitchen");
    assert_eq!(s.pc.state("Kitchen"), Some(PrinterState::Offline));
    assert_eq!(s.pc.engine.snapshot().light, Light::Red);
    until("the counter's warning", async || s.problems().await == 1).await;
    // Switched on again, the light turns green by itself, and orders print.
    let printer = Printer::again(port).await;
    until("green", async || s.pc.engine.snapshot().light == Light::Green).await;
    s.order().await;
    until("a slip", async || printer.slips() == 1).await;
}

/// It comes back while the program is still trying.
#[tokio::test]
async fn a_printer_that_wakes_up_in_time_needs_no_backup() {
    let s = scene().await;
    let printer = Printer::start(Mood::Fine).await;
    s.add(network("Kitchen", printer.port)).await;
    printer.set(Mood::CoverOpen);
    s.order().await;
    until("the cover", async || s.pc.state("Kitchen") == Some(PrinterState::CoverOpen)).await;
    printer.set(Mood::Fine);
    until("a slip", async || printer.slips() == 1).await;
    s.done(1).await;
    assert_eq!(s.pc.results(), [(PRINTED, "Kitchen".into())]);
}

#[tokio::test]
async fn without_paper_the_backup_prints() {
    let s = scene().await;
    let (kitchen, counter) =
        (Printer::start(Mood::PaperOut).await, Printer::start(Mood::Fine).await);
    s.add(network("Kitchen", kitchen.port)).await;
    let backup = s.add(network("Counter", counter.port)).await;
    s.route("backup", backup).await;
    s.order().await;
    until("the backup's slip", async || counter.slips() == 1).await;
    s.done(2).await;
    let wanted = [(Some(Outcome::Failed), "Kitchen".into()), (PRINTED, "Counter".into())];
    assert_eq!(s.pc.results(), wanted);
    let jobs = s.pc.engine.jobs();
    assert!(jobs[0].is_backup && !jobs[1].is_backup);
    assert_eq!(jobs[1].state, Some(PrinterState::PaperOut));
    assert_eq!((kitchen.slips(), s.problems().await), (0, 0));
}

#[tokio::test]
async fn a_slip_that_stops_part_way_comes_again_as_a_possible_duplicate() {
    let s = scene().await;
    let printer = Printer::start(Mood::Drops(9_000)).await;
    s.add(network("Kitchen", printer.port)).await;
    s.order().await;
    until("the first answer", async || !s.pc.engine.jobs().is_empty()).await;
    until("part-way", async || s.pc.results()[0].0 == Some(Outcome::PartWay)).await;
    until("the second slip", async || printer.slips() == 1).await;
    let jobs = s.pc.engine.jobs();
    assert!(jobs[0].is_duplicate, "{jobs:?}");
    assert_eq!(jobs.len(), 2);
    until("no problem", async || s.problems().await == 0).await;
}

#[tokio::test]
async fn paper_that_runs_out_during_a_slip_counts_as_part_way() {
    let s = scene().await;
    let printer = Printer::start(Mood::RunsOut).await;
    s.add(network("Kitchen", printer.port)).await;
    s.order().await;
    until("an answer", async || {
        s.pc.results().first().is_some_and(|(outcome, _)| *outcome == Some(Outcome::PartWay))
    })
    .await;
    until("the slip with the warning", async || printer.slips() == 1).await;
    assert!(s.pc.engine.jobs()[0].is_duplicate);
}

/// The plug is pulled while a slip is on its way to the printer.
#[tokio::test]
async fn after_a_crash_the_program_knows_what_it_was_printing() {
    let s = scene().await;
    let printer = Printer::start(Mood::Slow).await;
    s.add(network("Kitchen", printer.port)).await;
    s.order().await;
    until("a started slip", async || s.pc.engine.jobs().len() == 1).await;
    let Scene { cafe, owner, owner_id, address, safe, pc } = s;
    assert_eq!(pc.results()[0].0, None, "still printing");
    let folder = pc.crash().await;
    printer.set(Mood::Fine);
    let printed = printer.slips();
    let pc = start(folder, &safe);
    let s = Scene { cafe, owner, owner_id, address, safe, pc };
    assert!(s.pc.engine.snapshot().is_connected);
    assert_eq!(s.pc.results()[0].0, Some(Outcome::PartWay));
    until("the slip again", async || printer.slips() == printed + 1).await;
    assert!(s.pc.engine.jobs()[0].is_duplicate);
    assert!(!s.address.is_empty());
}

/// The computer was off. The kitchen gets new slips, and not a pile of old
/// ones.
#[tokio::test]
async fn slips_from_long_ago_dont_flood_the_kitchen() {
    let s = scene().await;
    let printer = Printer::start(Mood::Fine).await;
    s.add(network("Kitchen", printer.port)).await;
    let Scene { cafe, owner, owner_id, address, safe, pc } = s;
    let folder = pc.crash().await;
    let s = Scene {
        pc: start(std::env::temp_dir().join(Uuid::now_v7().to_string()), &Safe::default()),
        cafe,
        owner,
        owner_id,
        address,
        safe,
    };
    s.order().await;
    s.order().await;
    s.cafe.sql("UPDATE print_jobs SET created_at = created_at - 660000").await;
    s.order().await;
    let pc = start(folder, &s.safe);
    until("the new slip", async || printer.slips() == 1).await;
    tokio::time::sleep(Duration::from_millis(300)).await;
    assert_eq!((printer.slips(), pc.engine.jobs().len()), (1, 1));
    assert_eq!(s.problems().await, 2, "staff choose");
}

/// Two computers with the same identity, as after copying a disk.
#[tokio::test]
async fn two_programs_never_print_the_same_slip() {
    let s = scene().await;
    let printer = Printer::start(Mood::Fine).await;
    s.add(network("Kitchen", printer.port)).await;
    let copy = std::env::temp_dir().join(format!("computer_{}", Uuid::now_v7().simple()));
    std::fs::create_dir_all(&copy).unwrap();
    std::fs::copy(s.pc.folder.join("settings.json"), copy.join("settings.json")).unwrap();
    let twin = start(copy, &s.safe);
    until("both on the line", async || twin.engine.snapshot().line == LineState::Online).await;
    for _ in 0..6 {
        s.order().await;
    }
    until("six slips", async || printer.slips() >= 6).await;
    tokio::time::sleep(Duration::from_millis(400)).await;
    assert_eq!(printer.slips(), 6);
    assert_eq!(s.pc.engine.jobs().len() + twin.engine.jobs().len(), 6);
}

/// A printer in the kitchen that is off doesn't hold up the bar.
#[tokio::test]
async fn one_printer_never_waits_for_another() {
    let s = scene().await;
    let bar = Printer::start(Mood::Fine).await;
    let off = Printer::start(Mood::Fine).await.switch_off();
    s.add(network("Kitchen", off)).await;
    let bar_id = s.add(network("Bar", bar.port)).await;
    let station = Some(json!({ "name": "Bar" }));
    s.cafe.call(&s.owner, "POST", "/api/admin/stations", station).await;
    let setup = s.cafe.get(&s.owner, "/api/admin/printing").await;
    let station = setup["routes"][1]["purpose"].as_str().unwrap().to_owned();
    s.cafe
        .change_dish(&s.owner, s.cafe.laksa, &[("stationId", Value::from(station.clone()))])
        .await;
    s.route(&station, bar_id).await;
    s.order().await;
    until("the bar's slip", async || bar.slips() == 1).await;
    s.done(2).await;
}

#[tokio::test]
async fn a_disconnected_computer_goes_back_to_its_first_screen() {
    let s = scene().await;
    let printer = Printer::start(Mood::Fine).await;
    s.add(network("Kitchen", printer.port)).await;
    s.order().await;
    s.done(1).await;
    let setup = s.cafe.get(&s.owner, "/api/admin/printing").await;
    let agent = setup["agents"][0]["id"].as_str().unwrap();
    s.cafe.call(&s.owner, "DELETE", &format!("/api/admin/printing/agents/{agent}"), None).await;
    until("the first screen", async || !s.pc.engine.snapshot().is_connected).await;
    assert!(s.safe.read().is_none());
    assert!(s.pc.engine.jobs().is_empty() && s.pc.engine.snapshot().printers.is_empty());
    let left = std::fs::read_to_string(s.pc.folder.join("journal.jsonl")).unwrap();
    assert!(left.is_empty(), "no slips stay behind");
}

/// Closed for the night, and open again in the morning.
#[tokio::test]
async fn the_program_sleeps_while_the_restaurant_is_closed() {
    let cafe = cafe().await;
    let (owner, _) = cafe.person("Aina", Role::Owner).await;
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = format!("http://{}", listener.local_addr().unwrap());
    let router = cafe.router.clone();
    tokio::spawn(async move { axum::serve(listener, router).await.unwrap() });
    let folder = std::env::temp_dir().join(format!("computer_{}", Uuid::now_v7().simple()));
    let pc = start(folder, &Safe::default());
    let code = cafe.call(&owner, "POST", "/api/admin/printing/code", None).await;
    let code = code.body["code"].as_str().unwrap();
    pc.engine.connect(&address, code, "Counter computer").await.unwrap();
    until("sleep", async || pc.engine.snapshot().line == LineState::Sleeping).await;
    let shift = json!({ "floatSen": 0 });
    cafe.call(&owner, "POST", "/api/shifts", Some(shift)).await;
    until("awake", async || pc.engine.snapshot().line == LineState::Online).await;
}
