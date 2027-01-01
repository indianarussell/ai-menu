//! Sections 4.6, 4.7 and 4.9 of the requirements: bills, payments, refunds,
//! shifts and sales.

mod support;

use axum::http::{Request, StatusCode};
use domain::Role;
use serde_json::{Value, json};
use support::{Cafe, PIN, Person, Reply, cafe, finish};
use uuid::Uuid;

const SHIFT: &str = "/api/shifts/current";

fn id(value: &Value) -> &str {
    value["id"].as_str().unwrap()
}

/// A café with a 10% service charge, and its owner signed in.
async fn charging_cafe() -> (Cafe, Person) {
    let cafe = cafe().await;
    let staff = cafe.staff().await;
    set(&cafe, &staff, &[("serviceChargeBp", json!(1000))]).await;
    (cafe, staff)
}

/// With a shift open too, and RM 200 in the drawer.
async fn open_cafe() -> (Cafe, Person) {
    let (cafe, staff) = charging_cafe().await;
    let reply = cafe.call(&staff, "POST", "/api/shifts", Some(json!({ "floatSen": 20_000 }))).await;
    assert_eq!(reply.status, StatusCode::CREATED, "{}", reply.body);
    (cafe, staff)
}

async fn step(cafe: &Cafe, staff: &Person, round: &Value, steps: &[&str]) -> Value {
    let board = cafe.get(staff, "/api/rounds").await;
    let all = board["rounds"].as_array().unwrap();
    let mut now = all.iter().find(|other| other["id"] == round["id"]).unwrap().clone();
    for step in steps {
        let path = format!("/api/rounds/{}/{step}", id(round));
        let seen = json!({ "version": now["version"] });
        let reply = cafe.call(staff, "POST", &path, Some(seen)).await;
        assert_eq!(reply.status, StatusCode::OK, "{step}: {}", reply.body);
        now = reply.body;
    }
    now
}

const SERVED: [&str; 3] = ["accept", "ready", "serve"];

async fn issue(cafe: &Cafe, staff: &Person, party: &Value) -> Reply {
    let path = format!("/api/sessions/{}/bill", party.as_str().unwrap());
    cafe.call(staff, "POST", &path, None).await
}

/// One Nasi Lemak and one Laksa, RM 35.40 before service charge, at table 4,
/// and its bill.
async fn billed(cafe: &Cafe, staff: &Person, steps: &[&str]) -> (Person, Value, Value) {
    let guest = cafe.guest().await;
    let round = cafe.order(&guest).await;
    step(cafe, staff, &round, steps).await;
    let reply = issue(cafe, staff, &round["sessionId"]).await;
    assert_eq!(reply.status, StatusCode::CREATED, "{}", reply.body);
    (guest, round, reply.body)
}

async fn change(
    cafe: &Cafe,
    who: &Person,
    method: &str,
    bill: &Value,
    what: &str,
    body: Value,
) -> Reply {
    cafe.call(who, method, &format!("/api/bills/{}/{what}", id(bill)), Some(body)).await
}

async fn with_key(cafe: &Cafe, who: &Person, path: &str, key: &str, body: Value) -> Reply {
    let request = Request::builder().method("POST").uri(path).header("idempotency-key", key);
    finish(cafe.raw(who, request, Some(body)).await).await
}

async fn pay(cafe: &Cafe, who: &Person, bill: &Value, more: Value) -> Reply {
    let mut body = json!({ "version": bill["version"], "method": "cash" });
    for (field, value) in more.as_object().unwrap() {
        body[field] = value.clone();
    }
    let path = format!("/api/bills/{}/payments", id(bill));
    with_key(cafe, who, &path, &Uuid::now_v7().to_string(), body).await
}

fn refused(reply: &Reply) -> (u16, &str) {
    (reply.status.as_u16(), reply.body["field"].as_str().or(reply.body["code"].as_str()).unwrap())
}

async fn set(cafe: &Cafe, staff: &Person, fields: &[(&str, Value)]) {
    let mut settings = cafe.get(staff, "/api/admin/settings").await;
    for (field, value) in fields {
        settings[*field] = value.clone();
    }
    let reply = cafe.call(staff, "PUT", "/api/admin/settings", Some(settings)).await;
    assert_eq!(reply.status, StatusCode::NO_CONTENT, "{}", reply.body);
}

async fn round_status(cafe: &Cafe, staff: &Person, round: &Value) -> Value {
    step(cafe, staff, round, &[]).await["status"].clone()
}

async fn parties(cafe: &Cafe, staff: &Person) -> Vec<Value> {
    cafe.get(staff, "/api/tables").await["parties"].as_array().unwrap().clone()
}

#[tokio::test]
async fn paying_a_served_bill_finishes_everything() {
    let (cafe, staff) = open_cafe().await;
    let (guest, round, bill) = billed(&cafe, &staff, &SERVED).await;
    // RM 35.40 and 10% service charge.
    assert_eq!((&bill["number"], &bill["label"]), (&json!(1), &json!("4")));
    assert_eq!(bill["totals"]["totalSen"], 3894);
    assert_eq!(bill["parts"][0]["roundedDueSen"], 3895);
    let party = &parties(&cafe, &staff).await[0];
    assert_eq!((&party["status"], &party["dueSen"]), (&json!("bill_requested"), &json!(3894)));
    assert_eq!(party["billId"], bill["id"]);

    let paid = pay(&cafe, &staff, &bill, json!({ "tenderedSen": 5000 })).await;
    assert_eq!(paid.status, StatusCode::OK, "{}", paid.body);
    assert_eq!((&paid.body["status"], &paid.body["dueSen"]), (&json!("settled"), &json!(0)));
    assert_eq!(paid.body["roundingSen"], 1);
    let payment = &paid.body["payments"][0];
    assert_eq!((&payment["amountSen"], &payment["changeSen"]), (&json!(3895), &json!(1105)));

    assert_eq!(round_status(&cafe, &staff, &round).await, "completed");
    assert!(parties(&cafe, &staff).await.is_empty(), "the table is free again");
    assert_eq!(
        cafe.call(&guest, "GET", "/api/guest/basket", None).await.body["code"],
        "session_closed"
    );
    assert_eq!(cafe.get(&staff, "/api/bills").await[0]["id"], bill["id"]);
}

#[tokio::test]
async fn a_round_completes_when_it_is_served_and_paid_in_any_order() {
    let (cafe, staff) = open_cafe().await;
    let (_, round, bill) = billed(&cafe, &staff, &["accept"]).await;
    let paid = pay(&cafe, &staff, &bill, json!({ "method": "card" })).await.body;
    assert_eq!((&paid["status"], &paid["roundingSen"]), (&json!("settled"), &json!(0)));
    let party = &parties(&cafe, &staff).await[0];
    assert_eq!((&party["hasPaid"], &party["dueSen"]), (&json!(true), &json!(0)));
    assert_eq!(party["status"], "open", "they still wait for their food");

    // They are still hungry: the next orders go on a bill of their own.
    let more = cafe.order(&cafe.guest().await).await;
    let party = &parties(&cafe, &staff).await[0];
    assert_eq!(party["dueSen"], 3894);
    step(&cafe, &staff, &round, &["ready", "serve"]).await;
    assert_eq!(round_status(&cafe, &staff, &round).await, "completed");
    assert_eq!(parties(&cafe, &staff).await.len(), 1, "the second order is open");

    step(&cafe, &staff, &more, &["accept"]).await;
    let second = issue(&cafe, &staff, &more["sessionId"]).await.body;
    assert_eq!((&second["number"], second["lines"].as_array().unwrap().len()), (&json!(2), 2));
    pay(&cafe, &staff, &second, json!({})).await;
    step(&cafe, &staff, &more, &["ready", "serve"]).await;
    assert!(parties(&cafe, &staff).await.is_empty(), "served last, so serving closes the table");
}

/// Trace number 5: orders that nobody paid for are not sales.
#[tokio::test]
async fn sales_exclude_unpaid_and_tax() {
    let (cafe, staff) = open_cafe().await;
    set(&cafe, &staff, &[("sstNumber", json!("W10-1808-32000001"))]).await;
    let (_, _, bill) = billed(&cafe, &staff, &SERVED).await;
    let board = cafe.get(&staff, "/api/rounds").await;
    assert_eq!(
        board["figures"],
        json!({ "active": 0, "waiting": 0, "served": 1, "netSalesSen": 0 })
    );
    // 6% of 35.40. Never of the service charge.
    assert_eq!(bill["totals"]["taxes"][0]["amountSen"], 212);
    pay(&cafe, &staff, &bill, json!({})).await;
    cafe.order(&cafe.guest_at("5").await).await;
    let board = cafe.get(&staff, "/api/rounds").await;
    assert_eq!(board["figures"]["netSalesSen"], 3540);

    let today = board["businessDate"].as_str().unwrap();
    let path = format!("/api/admin/reports/sales?from={today}&to={today}");
    let report = cafe.get(&staff, &path).await;
    let sales = &report["sales"];
    assert_eq!((&sales["bills"], &sales["netSen"]), (&json!(1), &json!(3540)));
    assert_eq!((&sales["totalSen"], &sales["roundingSen"]), (&json!(4106), &json!(-1)));
    assert_eq!(report["days"][0]["day"], today);
    assert_eq!(report["categories"][0], json!({ "name": "Mains", "quantity": 2, "netSen": 3540 }));
    assert_eq!(report["dishes"][0]["name"], "Nasi Lemak");
    assert_eq!(report["methods"][0]["takenSen"], 4105);
    let wrong =
        cafe.call(&staff, "GET", "/api/admin/reports/sales?from=2026-01-01&to=2027-01-01", None);
    assert_eq!(refused(&wrong.await), (422, "range"));
}

#[tokio::test]
async fn an_issued_bill_freezes_the_orders_until_it_is_reopened() {
    let (cafe, staff) = open_cafe().await;
    let guest = cafe.guest().await;
    let round = cafe.order(&guest).await;
    let waiting = issue(&cafe, &staff, &round["sessionId"]).await;
    assert_eq!(refused(&waiting), (422, "new_orders"), "nobody accepted it yet");
    let now = step(&cafe, &staff, &round, &["accept"]).await;
    let bill = issue(&cafe, &staff, &round["sessionId"]).await.body;
    assert_eq!(refused(&issue(&cafe, &staff, &round["sessionId"]).await), (422, "bill_issued"));

    // Nothing may change behind the cashier's back.
    let lines = cafe.fill(&guest, &[(cafe.nasi, 1)]).await;
    let more = cafe.send(&guest, "one-more-please", &lines).await;
    assert_eq!(refused(&more), (422, "bill_issued"));
    let round = step(&cafe, &staff, &round, &[]).await;
    assert_eq!(round["billId"], bill["id"]);
    assert_ne!(round["version"], now["version"], "an older screen has to look again");
    let path = format!("/api/rounds/{}/cancel", id(&round));
    let body = json!({ "version": round["version"], "reason": "Burnt" });
    assert_eq!(refused(&cafe.call(&staff, "POST", &path, Some(body)).await), (422, "on_bill"));
    cafe.guest_at("5").await;
    let party = round["sessionId"].as_str().unwrap();
    let other = parties(&cafe, &staff).await;
    let other = other.iter().find(|party| party["label"] == "5").unwrap();
    let merge = format!("/api/sessions/{party}/merge");
    let merged = cafe.call(&staff, "POST", &merge, Some(json!({ "fromId": other["id"] }))).await;
    assert_eq!(refused(&merged), (422, "on_bill"));

    // Its table can still move, and the bill goes with it.
    let to = json!({ "tableId": cafe.table("7").await.id.0 });
    let moved = cafe.call(&staff, "POST", &format!("/api/sessions/{party}/move"), Some(to)).await;
    assert_eq!(moved.status, StatusCode::NO_CONTENT, "{}", moved.body);
    let path = format!("/api/bills/{}", id(&bill));
    let bill = cafe.get(&staff, &path).await;
    assert_eq!(bill["label"], "7");

    let seen = json!({ "version": bill["version"] });
    let reopened = change(&cafe, &staff, "POST", &bill, "reopen", seen).await;
    assert_eq!(reopened.status, StatusCode::NO_CONTENT, "{}", reopened.body);
    let more = cafe.send(&guest, "one-more-please", &lines).await;
    assert_eq!(more.status, StatusCode::CREATED, "{}", more.body);
    step(&cafe, &staff, &more.body, &["accept"]).await;
    let second = issue(&cafe, &staff, &round["sessionId"]).await.body;
    assert_eq!((&second["number"], second["lines"].as_array().unwrap().len()), (&json!(2), 3));
    let old = pay(&cafe, &staff, &cafe.get(&staff, &path).await, json!({})).await;
    assert_eq!(refused(&old), (422, "bill_reopened"));
}

#[tokio::test]
async fn a_bill_with_a_payment_can_not_be_reopened_until_it_is_voided() {
    let (cafe, staff) = open_cafe().await;
    let (_, _, bill) = billed(&cafe, &staff, &SERVED).await;
    // A deposit, and a wrong method.
    let bill = pay(&cafe, &staff, &bill, json!({ "amountSen": 1000 })).await.body;
    assert_eq!((&bill["status"], &bill["dueSen"]), (&json!("issued"), &json!(2894)));
    let seen = json!({ "version": bill["version"] });
    let reopened = change(&cafe, &staff, "POST", &bill, "reopen", seen).await;
    assert_eq!(refused(&reopened), (422, "already_paid"));
    let off = json!({ "version": bill["version"], "percentBp": 1000, "reason": "Regular" });
    assert_eq!(
        refused(&change(&cafe, &staff, "PUT", &bill, "discount", off).await),
        (422, "already_paid")
    );

    let path = format!("/api/payments/{}/void", id(&bill["payments"][0]));
    let voided = cafe.call(&staff, "POST", &path, Some(json!({ "reason": "Paid by card" }))).await;
    assert_eq!(voided.status, StatusCode::OK, "{}", voided.body);
    assert_eq!(voided.body["payments"][0]["voidReason"], "Paid by card");
    assert_eq!(voided.body["dueSen"], 3894);
    let twice = cafe.call(&staff, "POST", &path, Some(json!({ "reason": "Again" }))).await;
    assert_eq!(refused(&twice), (422, "payment"));
    let seen = json!({ "version": voided.body["version"] });
    let reopened = change(&cafe, &staff, "POST", &bill, "reopen", seen).await;
    assert_eq!(reopened.status, StatusCode::NO_CONTENT, "{}", reopened.body);
}

#[tokio::test]
async fn friends_split_a_bill_in_every_way() {
    let (cafe, staff) = open_cafe().await;
    let (mei, ben) = (cafe.guest().await, cafe.guest().await);
    let name = json!({ "nickname": "Mei" });
    cafe.call(&mei, "PUT", "/api/guest/nickname", Some(name)).await;
    let mut lines = cafe.fill(&mei, &[(cafe.nasi, 2)]).await;
    lines.extend(cafe.fill(&ben, &[(cafe.laksa, 1)]).await);
    let round = cafe.send(&ben, "both-of-us", &lines).await.body;
    step(&cafe, &staff, &round, &SERVED).await;
    let bill = issue(&cafe, &staff, &round["sessionId"]).await.body;
    // 37.80 + 16.50 = 54.30, and 5.43 service charge.
    assert_eq!(bill["totals"]["totalSen"], 5973);
    let amounts = |bill: &Value| -> Vec<i64> {
        let parts = bill["parts"].as_array().unwrap().iter();
        parts.map(|part| part["amountSen"].as_i64().unwrap()).collect()
    };
    let by = json!({ "version": bill["version"], "split": "by_guest" });
    let bill = change(&cafe, &staff, "PUT", &bill, "splits", by).await.body;
    assert_eq!(amounts(&bill), [4158, 1815]);
    assert_eq!(
        (&bill["parts"][0]["name"], &bill["parts"][1]["guestNumber"]),
        (&json!("Mei"), &json!(2))
    );

    let equally = json!({ "version": bill["version"], "split": "equally", "people": 4 });
    let bill = change(&cafe, &staff, "PUT", &bill, "splits", equally).await.body;
    assert_eq!(amounts(&bill), [1494, 1493, 1493, 1493]);

    let pick = |line: &Value, quantity: u32| json!({ "lineId": line["id"], "quantity": quantity });
    let (nasi, laksa) = (&bill["lines"][0], &bill["lines"][1]);
    let some = json!([[pick(nasi, 1)], [pick(laksa, 1)]]);
    let wrong = json!({ "version": bill["version"], "split": "by_item", "parts": some });
    let wrong = change(&cafe, &staff, "PUT", &bill, "splits", wrong).await;
    assert_eq!(refused(&wrong), (422, "split"), "one Nasi Lemak is nobody's");
    let all = json!([[pick(nasi, 1)], [pick(nasi, 1), pick(laksa, 1)]]);
    let fair = json!({ "version": bill["version"], "split": "by_item", "parts": all });
    let bill = change(&cafe, &staff, "PUT", &bill, "splits", fair).await.body;
    assert_eq!(amounts(&bill), [2079, 3894]);

    // Both pay cash, each rounded on their own.
    let bill = pay(&cafe, &staff, &bill, json!({ "part": 1 })).await.body;
    assert_eq!((&bill["status"], &bill["dueSen"]), (&json!("issued"), &json!(2079)));
    let whole = json!({ "version": bill["version"], "split": "whole" });
    assert_eq!(
        refused(&change(&cafe, &staff, "PUT", &bill, "splits", whole).await),
        (422, "already_paid")
    );
    let bill = pay(&cafe, &staff, &bill, json!({ "part": 0 })).await.body;
    assert_eq!((&bill["status"], &bill["roundingSen"]), (&json!("settled"), &json!(2)));
}

#[tokio::test]
async fn electronic_payments_need_a_reference() {
    let (cafe, staff) = open_cafe().await;
    let (_, _, bill) = billed(&cafe, &staff, &SERVED).await;
    let bare = pay(&cafe, &staff, &bill, json!({ "method": "duitnow_qr" })).await;
    assert_eq!(refused(&bare), (422, "reference"));
    let odd = pay(&cafe, &staff, &bill, json!({ "amountSen": 1001 })).await;
    assert_eq!(refused(&odd), (422, "five_sen"));
    let short = pay(&cafe, &staff, &bill, json!({ "tenderedSen": 1000 })).await;
    assert_eq!(refused(&short), (422, "tendered"));
    let paid = json!({ "method": "duitnow_qr", "reference": "MBB 8812" });
    let paid = pay(&cafe, &staff, &bill, paid).await.body;
    assert_eq!((&paid["status"], &paid["roundingSen"]), (&json!("settled"), &json!(0)));
    assert_eq!(paid["payments"][0]["reference"], "MBB 8812");
}

async fn approve(
    cafe: &Cafe,
    who: &Person,
    boss: Uuid,
    action: &str,
    on: &Value,
    sen: i64,
) -> Value {
    let body = json!({
        "action": action, "targetId": on["id"], "amountSen": sen, "staffId": boss, "pin": PIN,
    });
    let reply = cafe.call(who, "POST", "/api/staff/approvals", Some(body)).await;
    assert!(reply.status.is_success(), "{}", reply.body);
    reply.body["id"].clone()
}

#[tokio::test]
async fn a_cashier_needs_a_manager_to_give_money_away() {
    let (cafe, _) = open_cafe().await;
    let boss = cafe.hire("Siti", Role::Owner, false).await;
    let (cashier, _) = cafe.person("Ravi", Role::Cashier).await;
    let (_, _, bill) = billed(&cafe, &cashier, &SERVED).await;

    let line = &bill["lines"][0];
    let wish = |percent: u32, approval: Value| {
        json!({ "version": bill["version"], "lineId": line["id"], "percentBp": percent,
                "reason": "Cold", "approvalId": approval })
    };
    let asked = change(&cafe, &cashier, "PUT", &bill, "discount", wish(5000, Value::Null)).await;
    assert_eq!((asked.status, &asked.body["amountSen"]), (StatusCode::FORBIDDEN, &json!(945)));
    let yes = approve(&cafe, &cashier, boss, "discount", &bill, 945).await;
    let more = change(&cafe, &cashier, "PUT", &bill, "discount", wish(10_000, yes.clone())).await;
    assert_eq!(more.body["code"], "approval_needed", "not what the manager agreed to");
    let bill = change(&cafe, &cashier, "PUT", &bill, "discount", wish(5000, yes)).await.body;
    assert_eq!((&bill["discountSen"], &bill["totals"]["netSen"]), (&json!(945), &json!(2595)));

    let bill = pay(&cafe, &cashier, &bill, json!({})).await.body;
    assert_eq!(bill["payments"][0]["amountSen"], 2855);
    let payment = &bill["payments"][0];
    let path = format!("/api/payments/{}/refunds", id(payment));
    let back = |sen: i64, approval: Value| json!({ "amountSen": sen, "reason": "Hair in soup", "approvalId": approval });
    let asked = with_key(&cafe, &cashier, &path, "refund-number-1", back(1000, Value::Null)).await;
    assert_eq!(asked.body["code"], "approval_needed");
    let yes = approve(&cafe, &cashier, boss, "refund", payment, 1000).await;
    let first = with_key(&cafe, &cashier, &path, "refund-number-1", back(1000, yes.clone())).await;
    assert_eq!(first.status, StatusCode::OK, "{}", first.body);
    // The connection broke, and the screen sends the same again.
    let again = with_key(&cafe, &cashier, &path, "refund-number-1", back(1000, yes)).await;
    assert_eq!(again.body["refunds"].as_array().unwrap().len(), 1);
    assert_eq!(again.body["payments"][0]["refundableSen"], 1855);
    assert_eq!(again.body["payments"][0]["amountSen"], 2855, "the payment never changes");
    let yes = approve(&cafe, &cashier, boss, "refund", payment, 1860).await;
    let much = with_key(&cafe, &cashier, &path, "refund-number-2", back(1860, yes)).await;
    assert_eq!(refused(&much), (422, "refund"));
}

#[tokio::test]
async fn waiters_and_the_kitchen_never_touch_money() {
    let (cafe, owner) = open_cafe().await;
    let (_, round, bill) = billed(&cafe, &owner, &["accept"]).await;
    let bill = pay(&cafe, &owner, &bill, json!({ "amountSen": 1000 })).await.body;
    let shift = cafe.get(&owner, SHIFT).await["shift"].clone();
    let (party, payment) = (round["sessionId"].as_str().unwrap(), id(&bill["payments"][0]));
    let (id, shift) = (id(&bill), id(&shift));
    let seen = || json!({ "version": bill["version"] });
    let routes = [
        ("POST", format!("/api/sessions/{party}/bill"), json!({})),
        ("GET", "/api/bills".into(), json!({})),
        ("GET", format!("/api/bills/{id}"), json!({})),
        ("POST", format!("/api/bills/{id}/reopen"), seen()),
        ("PUT", format!("/api/bills/{id}/splits"), json!({ "version": 1, "split": "whole" })),
        ("PUT", format!("/api/bills/{id}/discount"), seen()),
        ("POST", format!("/api/bills/{id}/payments"), json!({ "version": 1, "method": "cash" })),
        ("POST", format!("/api/payments/{payment}/void"), json!({ "reason": "X" })),
        ("GET", "/api/shifts".into(), json!({})),
        ("POST", "/api/shifts".into(), json!({ "floatSen": 0 })),
        ("GET", SHIFT.into(), json!({})),
        ("GET", format!("/api/shifts/{shift}"), json!({})),
        ("POST", format!("/api/shifts/{shift}/count"), json!({ "countedSen": 0 })),
        ("POST", format!("/api/shifts/{shift}/close"), json!({})),
        (
            "POST",
            format!("/api/shifts/{shift}/cash"),
            json!({ "kind": "out", "amountSen": 5, "reason": "X" }),
        ),
    ];
    for role in [Role::Waiter, Role::Kitchen] {
        let (person, _) = cafe.person("Sam", role).await;
        for (method, path, body) in &routes {
            let request = Request::builder()
                .method(*method)
                .uri(path)
                .header("idempotency-key", "not-with-my-role");
            let reply = finish(cafe.raw(&person, request, Some(body.clone())).await).await;
            assert_eq!(reply.body["code"], "not_allowed", "{role:?} {method} {path}");
        }
    }
    let (cashier, _) = cafe.person("Ravi", Role::Cashier).await;
    let report = "/api/admin/reports/sales?from=2027-01-01&to=2027-01-01";
    assert_eq!(cafe.get(&cashier, report).await["code"], "not_allowed");
}

#[tokio::test]
async fn a_shift_is_counted_before_it_says_what_should_be_there() {
    let (cafe, staff) = charging_cafe().await;
    let (_, _, bill) = billed(&cafe, &staff, &SERVED).await;
    assert_eq!(refused(&pay(&cafe, &staff, &bill, json!({})).await), (422, "no_shift"));
    let open = json!({ "floatSen": 20_000 });
    let shift = cafe.call(&staff, "POST", "/api/shifts", Some(open.clone())).await.body;
    let second = cafe.call(&staff, "POST", "/api/shifts", Some(open)).await;
    assert_eq!(refused(&second), (422, "shift_open"));
    pay(&cafe, &staff, &bill, json!({ "tenderedSen": 4000 })).await;
    let path = |what: &str| format!("/api/shifts/{}/{what}", id(&shift));
    let ice = json!({ "kind": "out", "amountSen": 1200, "reason": "Ice" });
    assert_eq!(cafe.call(&staff, "POST", &path("cash"), Some(ice)).await.status, StatusCode::OK);
    let none = json!({ "kind": "in", "amountSen": 1200, "reason": " " });
    assert_eq!(
        refused(&cafe.call(&staff, "POST", &path("cash"), Some(none)).await),
        (422, "reason")
    );

    let now = cafe.get(&staff, SHIFT).await;
    assert_eq!((&now["shift"]["payments"], &now["shift"]["count"]), (&json!(1), &Value::Null));
    assert!(!now.to_string().contains("expected"), "{now}");
    let early = cafe.call(&staff, "POST", &path("close"), None).await;
    assert_eq!(refused(&early), (422, "shift"));

    // 200.00 + 38.95 - 12.00 is 226.95, and the drawer holds 50 sen less.
    let count = json!({ "countedSen": 22_645 });
    let counted = cafe.call(&staff, "POST", &path("count"), Some(count)).await.body;
    assert_eq!(counted["count"]["differenceSen"], -50);
    let report = &counted["count"]["report"];
    assert_eq!(report["expectedCashSen"], 22_695);
    assert_eq!(
        (&report["sales"]["netSen"], &report["sales"]["roundingSen"]),
        (&json!(3540), &json!(1))
    );
    let again = json!({ "countedSen": 22_695 });
    let again = cafe.call(&staff, "POST", &path("count"), Some(again)).await;
    assert_eq!(refused(&again), (422, "shift_counted"));

    let fix = json!({ "countedSen": 22_695, "reason": "A coin under the tray" });
    let fixed = cafe.call(&staff, "POST", &path("corrections"), Some(fix)).await.body;
    assert_eq!(fixed["corrections"][0]["differenceSen"], 0);
    assert_eq!(fixed["count"]["differenceSen"], -50, "the first count stays");
    assert_eq!(
        cafe.call(&staff, "POST", &path("close"), None).await.status,
        StatusCode::NO_CONTENT
    );
    assert_eq!(cafe.get(&staff, SHIFT).await["shift"], Value::Null);
    let list = cafe.get(&staff, "/api/shifts").await;
    assert_eq!((&list[0]["status"], &list[0]["netSen"]), (&json!("closed"), &json!(3540)));
}

/// The done criterion: the Z-report's totals equal the sum of the payments,
/// whatever happened in the shift.
#[tokio::test]
async fn the_z_report_matches_the_payments_to_the_sen() {
    let (cafe, staff) = open_cafe().await;
    set(&cafe, &staff, &[("sstNumber", json!("W10-1808-32000001"))]).await;
    let mut kept = std::collections::BTreeMap::<String, i64>::new();
    let methods = [("cash", ""), ("card", ""), ("duitnow_qr", "A1"), ("e_wallet", "B2")];
    for (index, table) in ["1", "2", "3", "5", "6"].into_iter().enumerate() {
        let round = cafe.order(&cafe.guest_at(table).await).await;
        step(&cafe, &staff, &round, &SERVED).await;
        let mut bill = issue(&cafe, &staff, &round["sessionId"]).await.body;
        let people = u32::try_from(index).unwrap() + 2;
        let equally = json!({ "version": bill["version"], "split": "equally", "people": people });
        bill = change(&cafe, &staff, "PUT", &bill, "splits", equally).await.body;
        for part in 0..people {
            let (method, reference) = methods[(index + part as usize) % methods.len()];
            let wish = json!({ "part": part, "method": method, "reference": reference });
            let reply = pay(&cafe, &staff, &bill, wish).await;
            assert_eq!(reply.status, StatusCode::OK, "{}", reply.body);
            bill = reply.body;
            let taken = bill["payments"].as_array().unwrap().last().unwrap().clone();
            *kept.entry(method.into()).or_default() += taken["amountSen"].as_i64().unwrap();
        }
        assert_eq!(bill["status"], "settled");
    }
    // One party leaves a deposit, and one payment goes back.
    let (_, _, bill) = billed(&cafe, &staff, &["accept"]).await;
    let deposit = pay(&cafe, &staff, &bill, json!({ "amountSen": 1000 })).await;
    assert_eq!(deposit.status, StatusCode::OK, "{}", deposit.body);
    *kept.get_mut("cash").unwrap() += 1000;
    let settled = cafe.get(&staff, "/api/bills").await;
    let settled = settled.as_array().unwrap();
    let card = settled.iter().flat_map(|bill| bill["payments"].as_array().unwrap());
    let card = card.clone().find(|payment| payment["method"] == "card").unwrap();
    let path = format!("/api/payments/{}/refunds", id(card));
    let back = json!({ "amountSen": 333, "reason": "Wrong dish" });
    assert_eq!(with_key(&cafe, &staff, &path, "one-refund", back).await.status, StatusCode::OK);

    let shift = cafe.get(&staff, SHIFT).await["shift"].clone();
    let path = format!("/api/shifts/{}/count", id(&shift));
    let counted = json!({ "countedSen": 20_000 + kept["cash"] });
    let counted = cafe.call(&staff, "POST", &path, Some(counted)).await.body;
    assert_eq!(counted["count"]["differenceSen"], 0, "{counted}");
    let report = &counted["count"]["report"];
    for sum in report["methods"].as_array().unwrap() {
        assert_eq!(sum["takenSen"], kept[sum["method"].as_str().unwrap()], "{sum}");
    }
    let sen = |value: &Value| value.as_i64().unwrap();
    let sales = &report["sales"];
    assert_eq!((&sales["bills"], &report["heldSen"]), (&json!(5), &json!(1000)));
    assert_eq!(
        sen(&sales["totalSen"]) + sen(&sales["roundingSen"]) + 1000,
        kept.values().sum::<i64>()
    );
    assert_eq!(report["refunds"], json!({ "count": 1, "amountSen": 333 }));
}

#[tokio::test]
async fn a_deposit_from_yesterday_goes_back_as_a_refund_today() {
    let (cafe, staff) = open_cafe().await;
    let (_, _, bill) = billed(&cafe, &staff, &["accept"]).await;
    let bill = pay(&cafe, &staff, &bill, json!({ "amountSen": 1000 })).await.body;
    let shift = cafe.get(&staff, SHIFT).await["shift"].clone();
    let path = format!("/api/shifts/{}", id(&shift));
    let count = Some(json!({ "countedSen": 21_000 }));
    cafe.call(&staff, "POST", &format!("{path}/count"), count).await;
    let void = format!("/api/payments/{}/void", id(&bill["payments"][0]));
    let why = json!({ "reason": "Changed their mind" });
    let counted = cafe.call(&staff, "POST", &void, Some(why.clone())).await;
    assert_eq!(refused(&counted), (422, "shift_counted"));
    cafe.call(&staff, "POST", &format!("{path}/close"), None).await;

    cafe.call(&staff, "POST", "/api/shifts", Some(json!({ "floatSen": 20_000 }))).await;
    let back = cafe.call(&staff, "POST", &void, Some(why)).await.body;
    assert_eq!((&back["refunds"][0]["isUndo"], &back["dueSen"]), (&json!(true), &json!(3894)));
    assert_eq!(back["payments"][0]["voidReason"], Value::Null, "yesterday's report stands");
    let today = cafe.get(&staff, SHIFT).await["shift"].clone();
    let count = Some(json!({ "countedSen": 19_000 }));
    let path = format!("/api/shifts/{}/count", id(&today));
    let counted = cafe.call(&staff, "POST", &path, count).await.body;
    assert_eq!(counted["count"]["differenceSen"], 0);
}

/// Two cashiers, one bill, many times over: the money is taken once.
#[tokio::test]
async fn settle_once() {
    for attempt in 0..8 {
        let (cafe, staff) = open_cafe().await;
        let (other, _) = cafe.person("Ravi", Role::Cashier).await;
        let (_, _, bill) = billed(&cafe, &staff, &SERVED).await;
        let wish = || json!({ "method": "card" });
        let (one, two) =
            tokio::join!(pay(&cafe, &staff, &bill, wish()), pay(&cafe, &other, &bill, wish()));
        let (won, lost) = if one.status == StatusCode::OK { (one, two) } else { (two, one) };
        assert_eq!(won.body["status"], "settled", "{attempt}: {}", won.body);
        assert_eq!(refused(&lost), (422, "already_paid"), "{attempt}");
        let bills = cafe.get(&staff, "/api/bills").await;
        assert_eq!(bills[0]["payments"].as_array().unwrap().len(), 1);
    }
}

/// A shaky connection sends the same payment five times at once.
#[tokio::test]
async fn one_payment_however_often_it_is_sent() {
    let (cafe, staff) = open_cafe().await;
    let (_, _, bill) = billed(&cafe, &staff, &SERVED).await;
    let path = format!("/api/bills/{}/payments", id(&bill));
    let body = json!({ "version": bill["version"], "method": "cash", "amountSen": 1000 });
    let tries = (0..5).map(|_| with_key(&cafe, &staff, &path, "same-payment", body.clone()));
    for reply in futures::future::join_all(tries).await {
        // Late ones see a newer bill than they knew. The screen looks again
        // with the same key and gets the answer.
        assert!(matches!(reply.status.as_u16(), 200 | 409), "{}", reply.body);
    }
    let last = with_key(&cafe, &staff, &path, "same-payment", body.clone()).await.body;
    assert_eq!(last["payments"].as_array().unwrap().len(), 1);
    let other = json!({ "version": bill["version"], "method": "card" });
    let other = with_key(&cafe, &staff, &path, "same-payment", other).await;
    assert_eq!(other.body["code"], "retry_mismatch");
}

/// Serving the last dish and paying for it at the same moment. Whoever is
/// second finishes the order and frees the table.
#[tokio::test]
async fn serving_and_paying_together_still_close_the_table() {
    for attempt in 0..10 {
        let (cafe, staff) = open_cafe().await;
        let (_, round, bill) = billed(&cafe, &staff, &["accept", "ready"]).await;
        let now = step(&cafe, &staff, &round, &[]).await;
        let path = format!("/api/rounds/{}/serve", id(&round));
        let seen = Some(json!({ "version": now["version"] }));
        let (served, paid) = tokio::join!(
            cafe.call(&staff, "POST", &path, seen),
            pay(&cafe, &staff, &bill, json!({}))
        );
        assert_eq!(served.status, StatusCode::OK, "{attempt}: {}", served.body);
        assert_eq!(paid.body["status"], "settled", "{attempt}: {}", paid.body);
        assert_eq!(round_status(&cafe, &staff, &round).await, "completed", "{attempt}");
        assert!(parties(&cafe, &staff).await.is_empty(), "{attempt}");
    }
}

/// A payment that arrives while the drawer is being counted is in the count
/// or refused. It is never lost between two shifts.
#[tokio::test]
async fn paying_during_the_count() {
    for attempt in 0..8 {
        let (cafe, staff) = open_cafe().await;
        let (_, _, bill) = billed(&cafe, &staff, &SERVED).await;
        let shift = cafe.get(&staff, SHIFT).await["shift"].clone();
        let path = format!("/api/shifts/{}/count", id(&shift));
        let count = Some(json!({ "countedSen": 20_000 }));
        let (paid, counted) = tokio::join!(
            pay(&cafe, &staff, &bill, json!({ "method": "card" })),
            cafe.call(&staff, "POST", &path, count),
        );
        assert_eq!(counted.status, StatusCode::OK, "{attempt}: {}", counted.body);
        let card = &counted.body["count"]["report"]["methods"][1];
        let taken = card["takenSen"].as_i64().unwrap();
        if paid.status == StatusCode::OK {
            assert_eq!(taken, 3894, "{attempt}");
        } else {
            assert_eq!((refused(&paid), taken), ((422, "shift_counted"), 0), "{attempt}");
        }
    }
}

/// A diner orders while the cashier makes the bill. Either it is on the bill,
/// it waits for the counter, or the phone hears about the bill.
#[tokio::test]
async fn ordering_while_the_bill_is_made() {
    for attempt in 0..8 {
        let (cafe, staff) = open_cafe().await;
        let guest = cafe.guest().await;
        let round = cafe.order(&guest).await;
        step(&cafe, &staff, &round, &["accept"]).await;
        let lines = cafe.fill(&guest, &[(cafe.nasi, 1)]).await;
        let (sent, made) = tokio::join!(
            cafe.send(&guest, "late-order", &lines),
            issue(&cafe, &staff, &round["sessionId"]),
        );
        if sent.status == StatusCode::CREATED {
            assert_eq!(refused(&made), (422, "new_orders"), "{attempt}");
        } else {
            assert_eq!(refused(&sent), (422, "bill_issued"), "{attempt}");
            assert_eq!(made.body["totals"]["totalSen"], 3894, "{attempt}");
        }
    }
}

#[tokio::test]
async fn diners_see_an_estimate_until_the_bill_is_made() {
    let (cafe, staff) = open_cafe().await;
    let guest = cafe.guest().await;
    let bill = |who: Person| {
        let cafe = &cafe;
        async move { cafe.get(&who, "/api/guest/bill").await }
    };
    assert_eq!(bill(guest.clone()).await, json!({ "bills": [], "estimate": null }));
    let round = cafe.order(&guest).await;
    let now = bill(guest.clone()).await;
    assert_eq!((&now["bills"], &now["estimate"]["totalSen"]), (&json!([]), &json!(3894)));
    step(&cafe, &staff, &round, &["accept"]).await;
    let issued = issue(&cafe, &staff, &round["sessionId"]).await.body;
    let now = bill(guest.clone()).await;
    assert_eq!((&now["estimate"], &now["bills"][0]["dueSen"]), (&Value::Null, &json!(3894)));
    let wish = json!({ "method": "e_wallet", "reference": "TNG 77" });
    pay(&cafe, &staff, &issued, wish).await;
    let now = bill(guest).await;
    assert_eq!(now["bills"][0]["status"], "settled");
    assert!(!now.to_string().contains("TNG"), "how somebody paid is theirs");
}

#[tokio::test]
async fn takeaway_pays_no_service_charge_unless_the_owner_wants_it() {
    let (cafe, staff) = open_cafe().await;
    for (on, total) in [(false, 1890), (true, 2079)] {
        set(&cafe, &staff, &[("serviceChargeOnTakeaway", json!(on))]).await;
        let to = json!({ "tableId": null, "name": "Mei" });
        let party = cafe.call(&staff, "POST", "/api/sessions", Some(to)).await.body;
        let path = format!("/api/sessions/{}/rounds", id(&party));
        let order = json!({ "lines": [{ "dishId": cafe.nasi, "quantity": 1 }] });
        let round = with_key(&cafe, &staff, &path, &format!("takeaway-{on}"), order).await.body;
        assert_eq!(round["totals"]["totalSen"], total);
        step(&cafe, &staff, &round, &["accept"]).await;
        let bill = issue(&cafe, &staff, &party["id"]).await.body;
        assert_eq!((&bill["label"], &bill["totals"]["totalSen"]), (&json!("Mei"), &json!(total)));
    }
}

#[tokio::test]
async fn a_free_meal_and_a_table_that_left_without_ordering() {
    let (cafe, staff) = open_cafe().await;
    let (_, round, bill) = billed(&cafe, &staff, &SERVED).await;
    let party = round["sessionId"].as_str().unwrap();
    let close = format!("/api/sessions/{party}/close");
    assert_eq!(refused(&cafe.call(&staff, "POST", &close, None).await), (422, "unpaid"));
    let all =
        json!({ "version": bill["version"], "percentBp": 10_000, "reason": "Owner's family" });
    let bill = change(&cafe, &staff, "PUT", &bill, "discount", all).await.body;
    assert_eq!(bill["totals"]["totalSen"], 0);
    let done = pay(&cafe, &staff, &bill, json!({})).await.body;
    assert_eq!(
        (&done["status"], &done["payments"][0]["amountSen"]),
        (&json!("settled"), &json!(0))
    );
    assert!(parties(&cafe, &staff).await.is_empty());

    cafe.guest_at("5").await;
    let five = &parties(&cafe, &staff).await[0];
    let close = format!("/api/sessions/{}/close", id(five));
    assert_eq!(cafe.call(&staff, "POST", &close, None).await.status, StatusCode::NO_CONTENT);
}

#[tokio::test]
async fn every_step_with_money_is_in_the_log() {
    let (cafe, staff) = open_cafe().await;
    let (_, _, bill) = billed(&cafe, &staff, &SERVED).await;
    let off = json!({ "version": bill["version"], "amountSen": 40, "reason": "Regular" });
    let bill = change(&cafe, &staff, "PUT", &bill, "discount", off).await.body;
    let none = json!({ "version": bill["version"] });
    let bill = change(&cafe, &staff, "PUT", &bill, "discount", none).await.body;
    assert_eq!(bill["discountSen"], 0);
    pay(&cafe, &staff, &bill, json!({})).await;
    let log = cafe.get(&staff, "/api/admin/audit").await;
    let entries = log["entries"].as_array().unwrap();
    let actions: Vec<&str> =
        entries.iter().map(|entry| entry["action"].as_str().unwrap()).collect();
    for action in [
        "shift.opened",
        "bill.issued",
        "bill.discounted",
        "bill.discount_removed",
        "payment.taken",
        "table.closed",
    ] {
        assert!(actions.contains(&action), "{action} is missing from {actions:?}");
    }
}
