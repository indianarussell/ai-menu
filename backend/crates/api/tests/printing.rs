//! Section 4.10 of the requirements: kitchen slips on paper, and what happens
//! when a printer doesn't print.

mod support;

use axum::{
    body::Body,
    http::{Request, StatusCode, header},
};
use domain::Role;
use futures::future::join_all;
use print_protocol::{Kind, Mark, Ticket, agent::Job};
use serde_json::{Value, json};
use support::{Cafe, PIN, Person, Reply, cafe, finish};
use uuid::Uuid;

/// The print program on the counter's computer.
struct Program {
    credential: String,
    printers: Vec<Uuid>,
}

async fn ask(
    cafe: &Cafe,
    program: &Program,
    method: &str,
    path: &str,
    body: Option<Value>,
) -> Reply {
    let credential = format!("Bearer {}", program.credential);
    let request = Request::builder()
        .method(method)
        .uri(format!("/api/agent/{path}"))
        .header(header::AUTHORIZATION, credential);
    finish(cafe.raw(&Person::default(), request, body).await).await
}

async fn connect(cafe: &Cafe, owner: &Person) -> Program {
    let code = cafe.call(owner, "POST", "/api/admin/printing/code", None).await;
    assert_eq!(code.status, StatusCode::OK, "{}", code.body);
    let input = json!({ "code": code.body["code"], "name": "Counter computer" });
    let nobody = Person::default();
    let reply = cafe.call(&nobody, "POST", "/api/agent/connect", Some(input.clone())).await;
    assert_eq!(reply.status, StatusCode::OK, "{}", reply.body);
    let again = cafe.call(&nobody, "POST", "/api/agent/connect", Some(input)).await;
    assert_eq!(again.body["code"], "wrong_code", "a code works once");
    let credential = reply.body["credential"].as_str().unwrap().to_owned();
    assert_eq!(credential.len(), 64);
    Program { credential, printers: vec![] }
}

fn printer(id: Uuid, name: &str, state: &str) -> Value {
    json!({ "id": id, "name": name, "paperDots": 576, "state": state })
}

async fn add_printer(cafe: &Cafe, program: &mut Program, manager: Uuid, name: &str) -> Uuid {
    let id = Uuid::now_v7();
    let approval = json!({ "staffId": manager, "pin": PIN });
    let body = json!({ "printer": printer(id, name, "ready"), "approval": approval });
    let reply = ask(cafe, program, "POST", "printers", Some(body)).await;
    assert_eq!(reply.status, StatusCode::NO_CONTENT, "{}", reply.body);
    program.printers.push(id);
    id
}

/// A café with an owner, and a kitchen printer that works.
async fn printing_cafe() -> (Cafe, Person, Program) {
    let cafe = cafe().await;
    let (owner, id) = cafe.person("Aina", Role::Owner).await;
    let mut program = connect(&cafe, &owner).await;
    add_printer(&cafe, &mut program, id, "Kitchen").await;
    (cafe, owner, program)
}

async fn jobs(cafe: &Cafe, program: &Program) -> Vec<Job> {
    let reply = ask(cafe, program, "GET", "jobs", None).await;
    assert_eq!(reply.status, StatusCode::OK, "{}", reply.body);
    serde_json::from_value(reply.body["jobs"].clone()).unwrap()
}

fn slip(job: &Job) -> Ticket {
    Ticket::read(&job.ticket).unwrap()
}

async fn claim(cafe: &Cafe, program: &Program, job: &Job) -> Reply {
    let body = json!({ "version": job.version });
    ask(cafe, program, "POST", &format!("jobs/{}/claim", job.id), Some(body)).await
}

async fn report(cafe: &Cafe, program: &Program, job: &Job, outcome: &str) {
    let body = json!({ "outcome": outcome, "state": "offline" });
    let reply = ask(cafe, program, "POST", &format!("jobs/{}/result", job.id), Some(body)).await;
    assert_eq!(reply.status, StatusCode::NO_CONTENT, "{}", reply.body);
}

/// Claims every waiting job and says how it went. Returns the slips.
async fn print_all(cafe: &Cafe, program: &Program, outcome: &str) -> Vec<(Job, Ticket)> {
    let mut slips = vec![];
    for job in jobs(cafe, program).await {
        assert_eq!(claim(cafe, program, &job).await.status, StatusCode::OK);
        report(cafe, program, &job, outcome).await;
        slips.push((job.clone(), slip(&job)));
    }
    slips
}

async fn step(cafe: &Cafe, staff: &Person, round: &Value, step: &str, more: Value) -> Value {
    let board = cafe.get(staff, "/api/rounds").await;
    let all = board["rounds"].as_array().unwrap();
    let now = all.iter().find(|other| other["id"] == round["id"]).unwrap().clone();
    let mut body = json!({ "version": now["version"] });
    body.as_object_mut().unwrap().extend(more.as_object().unwrap().clone());
    let path = format!("/api/rounds/{}/{step}", round["id"].as_str().unwrap());
    let (method, path) = if step.is_empty() {
        ("PATCH", path.trim_end_matches('/').to_owned())
    } else {
        ("POST", path)
    };
    let reply = cafe.call(staff, method, &path, Some(body)).await;
    assert_eq!(reply.status, StatusCode::OK, "{step}: {}", reply.body);
    reply.body
}

async fn accepted(cafe: &Cafe, staff: &Person) -> Value {
    let round = cafe.order(&cafe.guest().await).await;
    step(cafe, staff, &round, "accept", json!({})).await
}

async fn health(cafe: &Cafe, staff: &Person) -> Value {
    cafe.get(staff, "/api/printing").await
}

async fn wait_minutes(cafe: &Cafe, minutes: i64) {
    let ms = minutes * 60_000;
    cafe.sql(&format!("UPDATE print_jobs SET created_at = created_at - {ms}")).await;
    let claims = format!("UPDATE print_jobs SET claimed_until = claimed_until - {ms}");
    cafe.sql(&claims).await;
}

#[tokio::test]
async fn an_accepted_order_prints_once_and_without_prices() {
    let (cafe, owner, program) = printing_cafe().await;
    let round = cafe.order(&cafe.guest().await).await;
    assert!(jobs(&cafe, &program).await.is_empty(), "nobody has accepted it");
    step(&cafe, &owner, &round, "accept", json!({})).await;
    let waiting = jobs(&cafe, &program).await;
    assert_eq!(waiting.len(), 1);
    let ticket = slip(&waiting[0]);
    assert_eq!((ticket.kind, ticket.table.as_str()), (Kind::Order, "4"));
    assert_eq!(ticket.order_number, round["orderNumber"].as_i64().unwrap());
    assert_eq!(ticket.lines.len(), 2);
    assert!(!waiting[0].ticket.to_lowercase().contains("sen"), "{}", waiting[0].ticket);
    print_all(&cafe, &program, "printed").await;
    assert!(jobs(&cafe, &program).await.is_empty());
    // A repeated answer, because the first reply got lost, changes nothing.
    report(&cafe, &program, &waiting[0], "failed").await;
    assert_eq!(health(&cafe, &owner).await["problems"], json!([]));
    // Cooking and serving print nothing.
    for name in ["ready", "serve"] {
        step(&cafe, &owner, &round, name, json!({})).await;
    }
    assert!(jobs(&cafe, &program).await.is_empty());
}

#[tokio::test]
async fn without_a_printer_orders_work_as_before() {
    let cafe = cafe().await;
    let owner = cafe.staff().await;
    accepted(&cafe, &owner).await;
    let health = health(&cafe, &owner).await;
    assert_eq!((&health["isOn"], &health["isOffline"]), (&json!(false), &json!(false)));
}

#[tokio::test]
async fn a_change_prints_only_what_is_new_and_a_void_prints_everything() {
    let (cafe, owner, program) = printing_cafe().await;
    let round = accepted(&cafe, &owner).await;
    print_all(&cafe, &program, "printed").await;
    let line = &round["lines"][0];
    let keep = json!({ "id": line["id"], "dishId": line["dishId"], "quantity": 3, "note": "" });
    let edit = json!({ "lines": [keep], "counterNote": "" });
    step(&cafe, &owner, &round, "", edit).await;
    let slips = print_all(&cafe, &program, "printed").await;
    assert_eq!(slips.len(), 1);
    let ticket = &slips[0].1;
    assert_eq!(ticket.kind, Kind::Change);
    let marks: Vec<(Mark, u32, u32)> =
        ticket.lines.iter().map(|line| (line.mark, line.was, line.quantity)).collect();
    assert_eq!(marks, [(Mark::Changed, 1, 3), (Mark::Struck, 0, 1)]);

    step(&cafe, &owner, &round, "cancel", json!({ "reason": "Guest left" })).await;
    let slips = print_all(&cafe, &program, "printed").await;
    assert_eq!((slips.len(), slips[0].1.kind), (1, Kind::Void));
    assert_eq!((slips[0].1.lines.len(), slips[0].1.reason.as_str()), (1, "Guest left"));
}

/// Nobody has seen the first slip, so the kitchen gets one correct slip and
/// not an order with its corrections.
#[tokio::test]
async fn a_change_before_printing_replaces_the_slip() {
    let (cafe, owner, program) = printing_cafe().await;
    let round = accepted(&cafe, &owner).await;
    let line = &round["lines"][0];
    let keep = json!({ "id": line["id"], "dishId": line["dishId"], "quantity": 2, "note": "" });
    step(&cafe, &owner, &round, "", json!({ "lines": [keep], "counterNote": "" })).await;
    let waiting = jobs(&cafe, &program).await;
    assert_eq!(waiting.len(), 1);
    let ticket = slip(&waiting[0]);
    assert_eq!((ticket.kind, ticket.lines.len()), (Kind::Order, 1));
    assert_eq!((ticket.lines[0].quantity, ticket.lines[0].mark), (2, Mark::None));
    step(&cafe, &owner, &round, "cancel", json!({ "reason": "Guest left" })).await;
    assert!(jobs(&cafe, &program).await.is_empty(), "there is nothing to take back");
}

/// Section 5.4: printer off, with a backup and without.
#[tokio::test]
async fn a_printer_that_is_off_hands_over_to_the_backup() {
    let (cafe, owner, mut program) = printing_cafe().await;
    accepted(&cafe, &owner).await;
    print_all(&cafe, &program, "failed").await;
    let now = health(&cafe, &owner).await;
    assert_eq!(now["problems"].as_array().unwrap().len(), 1, "{now}");
    assert_eq!(now["problems"][0]["isLate"], false);

    let manager = cafe.hire("Bala", Role::Cashier, true).await;
    let backup = add_printer(&cafe, &mut program, manager, "Counter").await;
    let route = json!({ "printerId": backup });
    let path = "/api/admin/printing/routes/backup";
    let reply = cafe.call(&owner, "PUT", path, Some(route)).await;
    assert_eq!(reply.status, StatusCode::NO_CONTENT, "{}", reply.body);

    // "Print Again" on the counter tries the kitchen's own printer first.
    let problem = now["problems"][0]["id"].as_str().unwrap();
    let path = format!("/api/printing/jobs/{problem}/print");
    let reply = cafe.call(&owner, "POST", &path, None).await;
    assert_eq!(reply.status, StatusCode::NO_CONTENT, "{}", reply.body);
    let twice = cafe.call(&owner, "POST", &path, None).await;
    assert_eq!(twice.status, StatusCode::CONFLICT);
    let first = print_all(&cafe, &program, "failed").await;
    assert_eq!(first[0].0.printer_id, program.printers[0]);
    assert!(!first[0].0.marks.is_copy, "it never printed");
    let second = print_all(&cafe, &program, "printed").await;
    assert_eq!((second[0].0.printer_id, second[0].0.marks.is_backup), (backup, true));
    assert_eq!(health(&cafe, &owner).await["problems"], json!([]));
}

/// Section 5.4: the connection drops part-way, or the program crashes.
#[tokio::test]
async fn a_slip_that_stopped_part_way_prints_again_as_a_possible_duplicate() {
    let (cafe, owner, program) = printing_cafe().await;
    accepted(&cafe, &owner).await;
    print_all(&cafe, &program, "part_way").await;
    assert_eq!(health(&cafe, &owner).await["problems"], json!([]), "nobody has to do anything");
    let again = print_all(&cafe, &program, "part_way").await;
    assert!(again[0].0.marks.is_duplicate);
    assert!(jobs(&cafe, &program).await.is_empty(), "not for ever");
    assert_eq!(health(&cafe, &owner).await["problems"].as_array().unwrap().len(), 1);
}

/// Section 5.4: the program was away and jobs piled up.
#[tokio::test]
async fn old_slips_wait_for_staff_instead_of_flooding_the_kitchen() {
    let (cafe, owner, program) = printing_cafe().await;
    accepted(&cafe, &owner).await;
    wait_minutes(&cafe, 11).await;
    // The counter knows, even while the program is still away.
    assert_eq!(health(&cafe, &owner).await["problems"][0]["isLate"], true);
    accepted(&cafe, &owner).await;
    let waiting = jobs(&cafe, &program).await;
    assert_eq!(waiting.len(), 1, "only the new one prints by itself");
    let old = health(&cafe, &owner).await["problems"].clone();
    assert_eq!(old.as_array().unwrap().len(), 1);
    let path = format!("/api/printing/jobs/{}", old[0]["id"].as_str().unwrap());
    for _ in 0..2 {
        let done = cafe.call(&owner, "POST", &format!("{path}/done"), None).await;
        assert_eq!(done.status, StatusCode::NO_CONTENT);
    }
    assert_eq!(health(&cafe, &owner).await["problems"], json!([]));
}

/// A claim that ran out: the program died before it could start.
#[tokio::test]
async fn a_forgotten_claim_is_given_out_again() {
    let (cafe, owner, program) = printing_cafe().await;
    accepted(&cafe, &owner).await;
    let job = jobs(&cafe, &program).await.remove(0);
    let claims = join_all((0..6).map(|_| claim(&cafe, &program, &job))).await;
    let won = claims.iter().filter(|reply| reply.status == StatusCode::OK).count();
    assert_eq!(won, 1, "one of six programs");
    assert!(jobs(&cafe, &program).await.is_empty());
    wait_minutes(&cafe, 2).await;
    let waiting = jobs(&cafe, &program).await;
    assert_eq!((waiting.len(), waiting[0].version), (1, 2));
}

/// Section 5.4: silent for 90 seconds while a shift is open.
#[tokio::test]
async fn a_silent_program_warns_only_while_the_restaurant_is_open() {
    let (cafe, owner, program) = printing_cafe().await;
    let away = "UPDATE print_agents SET last_seen_at = last_seen_at - 91000";
    cafe.sql(away).await;
    assert_eq!(health(&cafe, &owner).await["isOffline"], false, "closed");
    let float = json!({ "floatSen": 20_000 });
    cafe.call(&owner, "POST", "/api/shifts", Some(float)).await;
    assert_eq!(health(&cafe, &owner).await["isOffline"], false, "it may be on its way");
    cafe.sql("UPDATE shifts SET opened_at = opened_at - 91000").await;
    assert_eq!(health(&cafe, &owner).await["isOffline"], true);

    let printers = json!([printer(program.printers[0], "Kitchen 1", "paper_out")]);
    let body = json!({ "version": "1.0.0", "format": 1, "printers": printers });
    let reply = ask(&cafe, &program, "POST", "report", Some(body)).await;
    assert_eq!(reply.body["isAwake"], true, "{}", reply.body);
    let now = health(&cafe, &owner).await;
    assert_eq!(now["isOffline"], false);
    assert_eq!(now["stuck"][0]["status"], "paper_out");
    assert_eq!(now["stuck"][0]["name"], "Kitchen 1");
}

#[tokio::test]
async fn a_closed_restaurant_leaves_the_database_alone() {
    let (cafe, owner, program) = printing_cafe().await;
    let awake = async || ask(&cafe, &program, "GET", "awake", None).await;
    assert_eq!(awake().await.body["isAwake"], false);
    let second = awake().await;
    assert_eq!(second.headers["x-sql-statements"], "0");
    assert_eq!(second.body["isAwake"], false);
    // An order before anybody opened a shift still reaches the kitchen.
    accepted(&cafe, &owner).await;
    assert_eq!(awake().await.body["isAwake"], true);
    print_all(&cafe, &program, "printed").await;
    assert_eq!(awake().await.body["isAwake"], false);
    let float = json!({ "floatSen": 20_000 });
    cafe.call(&owner, "POST", "/api/shifts", Some(float)).await;
    assert_eq!(awake().await.body["isAwake"], true);
}

#[tokio::test]
async fn each_station_prints_on_its_own_printer() {
    let (cafe, owner, mut program) = printing_cafe().await;
    cafe.call(&owner, "POST", "/api/admin/stations", Some(json!({ "name": "Bar" }))).await;
    let setup = cafe.get(&owner, "/api/admin/printing").await;
    let bar = setup["routes"][1]["purpose"].as_str().unwrap().to_owned();
    let reply = cafe.change_dish(&owner, cafe.laksa, &[("stationId", json!(bar))]).await;
    assert!(reply.status.is_success(), "{}", reply.body);
    // Without a printer of its own, the bar's slip comes out in the kitchen.
    accepted(&cafe, &owner).await;
    let slips = print_all(&cafe, &program, "printed").await;
    assert_eq!(slips.len(), 2);
    assert!(slips.iter().all(|(job, _)| job.printer_id == program.printers[0]));
    assert!(slips.iter().any(|(_, ticket)| ticket.station == "Bar"));

    let manager = cafe.hire("Bala", Role::Cashier, true).await;
    let printer = add_printer(&cafe, &mut program, manager, "Bar").await;
    let path = format!("/api/admin/printing/routes/{bar}");
    let route = json!({ "printerId": printer });
    cafe.call(&owner, "PUT", &path, Some(route)).await;
    let setup = cafe.get(&owner, "/api/admin/printing").await;
    assert_eq!(setup["routes"][1]["stationName"], "Bar", "{setup}");
    assert_eq!(setup["routes"][1]["printerId"], json!(printer));
    let round = accepted(&cafe, &owner).await;
    let slips = print_all(&cafe, &program, "printed").await;
    for (job, ticket) in &slips {
        assert_eq!(job.printer_id == printer, ticket.station == "Bar");
    }

    // The counter prints the whole order again, marked as a copy.
    let (waiter, _) = cafe.person("Mei", Role::Waiter).await;
    let path = format!("/api/rounds/{}/print", round["id"].as_str().unwrap());
    let reply = cafe.call(&waiter, "POST", &path, None).await;
    assert_eq!(reply.status, StatusCode::NO_CONTENT, "{}", reply.body);
    let copies = print_all(&cafe, &program, "printed").await;
    assert_eq!(copies.len(), 2);
    assert!(copies.iter().all(|(job, _)| job.marks.is_copy));
    // At the program too.
    let path = format!("jobs/{}/again", slips[0].0.id);
    assert_eq!(ask(&cafe, &program, "POST", &path, None).await.status, StatusCode::NO_CONTENT);
    assert!(jobs(&cafe, &program).await[0].marks.is_copy);
    let log = cafe.get(&owner, "/api/admin/audit").await.to_string();
    assert!(log.contains("printing.again") && log.contains("Counter computer"), "{log}");
}

#[tokio::test]
async fn printers_need_a_manager_and_a_credential_opens_nothing_else() {
    let (cafe, owner, mut program) = printing_cafe().await;
    let waiter = cafe.hire("Mei", Role::Waiter, false).await;
    let manager = cafe.hire("Bala", Role::Cashier, true).await;
    let people = ask(&cafe, &program, "GET", "managers", None).await.body;
    assert_eq!(people["managers"].as_array().unwrap().len(), 2, "{people}");

    let id = program.printers[0];
    let path = format!("printers/{id}/remove");
    let by = |who: Uuid, pin: &str| Some(json!({ "staffId": who, "pin": pin }));
    let refused = ask(&cafe, &program, "POST", &path, by(waiter, PIN)).await;
    assert_eq!(refused.body["code"], "not_allowed");
    let wrong = ask(&cafe, &program, "POST", &path, by(manager, "582914")).await;
    assert_eq!((&wrong.body["code"], &wrong.body["triesLeft"]), (&json!("wrong_pin"), &json!(4)));
    let removed = ask(&cafe, &program, "POST", &path, by(manager, PIN)).await;
    assert_eq!(removed.status, StatusCode::NO_CONTENT, "{}", removed.body);
    assert_eq!(health(&cafe, &owner).await["isOn"], false);
    add_printer(&cafe, &mut program, manager, "Kitchen").await;
    assert_eq!(health(&cafe, &owner).await["isOn"], true);

    // Another program can't touch this one's jobs.
    accepted(&cafe, &owner).await;
    let job = jobs(&cafe, &program).await.remove(0);
    let other = connect(&cafe, &owner).await;
    assert!(jobs(&cafe, &other).await.is_empty());
    assert_eq!(claim(&cafe, &other, &job).await.status, StatusCode::NOT_FOUND);

    // The credential is no sign-in, and a sign-in is no credential.
    for path in ["/api/rounds", "/api/admin/printing", "/api/bills", "/api/printing"] {
        let request = Request::builder()
            .uri(path)
            .header(header::AUTHORIZATION, format!("Bearer {}", program.credential))
            .header(header::COOKIE, format!("kopi_device={}", program.credential));
        let reply = finish(cafe.raw(&Person::default(), request, None).await).await;
        assert_eq!(reply.status, StatusCode::UNAUTHORIZED, "{path}");
    }
    let reply = cafe.call(&owner, "GET", "/api/agent/jobs", None).await;
    assert_eq!(reply.status, StatusCode::UNAUTHORIZED);
    // A code for a tablet connects no program.
    let code = cafe.call(&owner, "POST", "/api/admin/devices/code", None).await;
    let input = json!({ "code": code.body["code"], "name": "X" });
    let reply = cafe.call(&Person::default(), "POST", "/api/agent/connect", Some(input)).await;
    assert_eq!(reply.body["code"], "wrong_code");

    let setup = cafe.get(&owner, "/api/admin/printing").await;
    let (waiter, _) = cafe.person("Siti", Role::Waiter).await;
    let reply = cafe.call(&waiter, "GET", "/api/admin/printing", None).await;
    assert_eq!(reply.status, StatusCode::FORBIDDEN);
    let agent = setup["agents"][0]["id"].as_str().unwrap();
    let path = format!("/api/admin/printing/agents/{agent}");
    let reply = cafe.call(&owner, "DELETE", &path, None).await;
    assert_eq!(reply.status, StatusCode::NO_CONTENT);
    for path in ["jobs", "awake", "events"] {
        let reply = ask(&cafe, &program, "GET", path, None).await;
        assert_eq!(reply.status, StatusCode::UNAUTHORIZED, "{path}");
    }
    let problems = health(&cafe, &owner).await;
    assert_eq!(problems["isOn"], false, "{problems}");
    // The other one leaves by itself.
    let left = ask(&cafe, &other, "POST", "disconnect", by(manager, PIN)).await;
    assert_eq!(left.status, StatusCode::NO_CONTENT);
    assert_eq!(cafe.get(&owner, "/api/admin/printing").await["agents"], json!([]));
}

/// The program hears of a new slip over its stream, without asking.
#[tokio::test]
async fn the_program_is_told_at_once() {
    use futures::StreamExt;
    let (cafe, owner, program) = printing_cafe().await;
    let request = Request::builder()
        .uri("/api/agent/events")
        .header(header::AUTHORIZATION, format!("Bearer {}", program.credential));
    let request = request.body(Body::empty()).unwrap();
    let response = tower::ServiceExt::oneshot(cafe.router.clone(), request).await.unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    let mut stream = response.into_body().into_data_stream();
    let hello = stream.next().await.unwrap().unwrap();
    assert!(String::from_utf8_lossy(&hello).contains("event: hello"));
    accepted(&cafe, &owner).await;
    let next = tokio::time::timeout(std::time::Duration::from_secs(5), stream.next()).await;
    let next = next.expect("no event").unwrap().unwrap();
    let text = String::from_utf8_lossy(&next).into_owned();
    assert!(text.contains("print.queued"), "{text}");
    assert!(!text.contains("round."), "only printing: {text}");
}
