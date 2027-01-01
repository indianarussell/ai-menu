//! Section 4.2 of the requirements: tables, visits and the shared basket.

mod support;

use axum::http::{Request, StatusCode};
use domain::{Payment, PaymentId, RoundId};
use serde_json::{Value, json};
use support::{Cafe, Person, Reply, cafe, cookie_from, finish};
use uuid::Uuid;

const FLOOR: &str = "/api/tables";
const SEAT: &str = "/api/guest/session";
const BASKET: &str = "/api/guest/basket";

/// The party at a table, as staff see it.
async fn party(cafe: &Cafe, staff: &Person, table: &str) -> Value {
    let id = json!(cafe.table(table).await.id.0);
    let floor = cafe.get(staff, FLOOR).await;
    let parties = floor["parties"].as_array().unwrap();
    let here = |party: &&Value| party["tableIds"].as_array().unwrap().contains(&id);
    parties.iter().find(here).cloned().unwrap_or(Value::Null)
}

async fn state_of(cafe: &Cafe, staff: &Person, table: &str) -> Value {
    let floor = cafe.get(staff, FLOOR).await;
    let tables = floor["tables"].as_array().unwrap();
    tables.iter().find(|other| other["label"] == table).unwrap()["state"].clone()
}

async fn act(cafe: &Cafe, staff: &Person, party: &Value, action: &str, body: Value) -> Reply {
    let path = format!("/api/sessions/{}/{action}", party["id"].as_str().unwrap());
    cafe.call(staff, "POST", &path, Some(body)).await
}

async fn serve(cafe: &Cafe, staff: &Person, round: &Value) {
    let mut version = cafe.get(staff, "/api/rounds").await["rounds"]
        .as_array()
        .unwrap()
        .iter()
        .find(|other| other["id"] == round["id"])
        .unwrap()["version"]
        .clone();
    for step in ["accept", "ready", "serve"] {
        let path = format!("/api/rounds/{}/{step}", round["id"].as_str().unwrap());
        let reply = cafe.call(staff, "POST", &path, Some(json!({ "version": version }))).await;
        assert_eq!(reply.status, StatusCode::OK, "{}", reply.body);
        version = reply.body["version"].clone();
    }
}

fn lines(basket: &Value) -> usize {
    basket["lines"].as_array().unwrap().len()
}

#[tokio::test]
async fn order_ignores_table_sent_by_client() {
    let cafe = cafe().await;
    let guest = cafe.guest_at("4").await;
    let line = cafe.fill(&guest, &[(cafe.nasi, 1)]).await;
    let request = Request::builder()
        .method("POST")
        .uri("/api/guest/rounds?table=9")
        .header("idempotency-key", "cheating");
    let body = json!({ "lineIds": line, "tableLabel": "9", "table": 9, "sessionId": Uuid::nil() });
    let round = finish(cafe.raw(&guest, request, Some(body)).await).await.body;
    assert_eq!(round["tableLabel"], "4", "{round}");
}

#[tokio::test]
async fn scanning_opens_a_table_and_friends_join_it() {
    let cafe = cafe().await;
    let staff = cafe.staff().await;
    assert_eq!(party(&cafe, &staff, "4").await, Value::Null);
    let mei = cafe.guest_at("4").await;
    let ben = cafe.guest_at("4").await;
    let there = party(&cafe, &staff, "4").await;
    assert_eq!((&there["guests"], &there["status"]), (&json!(2), &json!("open")));

    let seat = cafe.get(&ben, SEAT).await;
    assert_eq!(seat["tableLabel"], "4");
    let guests = seat["guests"].as_array().unwrap();
    assert_eq!((&guests[0]["number"], &guests[1]["number"]), (&json!(1), &json!(2)));
    assert_ne!(guests[0]["colour"], guests[1]["colour"]);
    assert_eq!(seat["myGuestId"], guests[1]["id"]);

    // Scanning again, after closing the page, keeps the same place.
    let again = cafe.scan(&mei, &cafe.key("4").await).await;
    assert_eq!(again.status, StatusCode::NO_CONTENT);
    assert!(!again.headers.contains_key("set-cookie"));
    assert_eq!(party(&cafe, &staff, "4").await["guests"], 2);
}

#[tokio::test]
async fn ten_phones_scanning_at_once_share_one_visit() {
    let cafe = cafe().await;
    let staff = cafe.staff().await;
    let key = cafe.key("4").await;
    let nobody = Person::default();
    let replies = futures::future::join_all((0..10).map(|_| cafe.scan(&nobody, &key))).await;
    let mut numbers = vec![];
    for reply in &replies {
        assert_eq!(reply.status, StatusCode::NO_CONTENT, "{}", reply.body);
        let phone = Person { cookie: Some(cookie_from(reply)) };
        let seat = cafe.get(&phone, SEAT).await;
        let me = seat["guests"].as_array().unwrap().iter().find(|g| g["id"] == seat["myGuestId"]);
        numbers.push(me.unwrap()["number"].as_i64().unwrap());
    }
    numbers.sort_unstable();
    assert_eq!(numbers, (1..=10).collect::<Vec<_>>());
    assert_eq!(cafe.get(&staff, FLOOR).await["parties"].as_array().unwrap().len(), 1);
}

#[tokio::test]
async fn a_replaced_key_stops_the_old_print() {
    let cafe = cafe().await;
    let staff = cafe.staff().await;
    let mei = cafe.guest_at("4").await;
    let old = cafe.key("4").await;
    let path = format!("/api/admin/tables/{}/key", cafe.table("4").await.id.0);
    assert_eq!(cafe.call(&staff, "POST", &path, None).await.status, StatusCode::NO_CONTENT);
    let reply = cafe.scan(&Person::default(), &old).await;
    assert_eq!((reply.status, &reply.body["code"]), (StatusCode::NOT_FOUND, &json!("wrong_qr")));
    assert!(!reply.headers.contains_key("set-cookie"), "it joined nothing");
    assert_ne!(cafe.key("4").await, old);
    // The people at the table notice nothing.
    assert_eq!(cafe.get(&mei, SEAT).await["tableLabel"], "4");
    assert_eq!(cafe.scan(&Person::default(), "").await.body["code"], "wrong_qr");
}

#[tokio::test]
async fn staff_can_be_the_ones_who_open_tables() {
    let cafe = cafe().await;
    let staff = cafe.staff().await;
    let mut settings = cafe.get(&staff, "/api/admin/settings").await;
    assert_eq!(settings["staffOpenTables"], false);
    settings["staffOpenTables"] = json!(true);
    cafe.call(&staff, "PUT", "/api/admin/settings", Some(settings)).await;

    let key = cafe.key("4").await;
    let refused = cafe.scan(&Person::default(), &key).await;
    assert_eq!(
        (refused.status, &refused.body["code"]),
        (StatusCode::FORBIDDEN, &json!("ask_staff"))
    );
    let four = json!({ "tableId": cafe.table("4").await.id.0 });
    let opened = cafe.call(&staff, "POST", "/api/sessions", Some(four.clone())).await;
    assert_eq!((opened.status, &opened.body["label"]), (StatusCode::CREATED, &json!("4")));
    assert_eq!(cafe.scan(&Person::default(), &key).await.status, StatusCode::NO_CONTENT);
    let twice = cafe.call(&staff, "POST", "/api/sessions", Some(four)).await;
    assert_eq!(twice.body["code"], "table_taken");
}

#[tokio::test]
async fn a_reserved_table_waits_for_staff() {
    let cafe = cafe().await;
    let staff = cafe.staff().await;
    let path = format!("/api/tables/{}/state", cafe.table("4").await.id.0);
    let set =
        async |state: &str| cafe.call(&staff, "PUT", &path, Some(json!({ "state": state }))).await;
    assert_eq!(set("reserved").await.status, StatusCode::NO_CONTENT);
    let key = cafe.key("4").await;
    assert_eq!(cafe.scan(&Person::default(), &key).await.body["code"], "ask_staff");
    set("vacant").await;
    assert_eq!(cafe.scan(&Person::default(), &key).await.status, StatusCode::NO_CONTENT);
    assert_eq!(set("reserved").await.body["code"], "table_taken", "people sit there");
}

#[tokio::test]
async fn a_closed_table_takes_no_more_orders() {
    let cafe = cafe().await;
    let staff = cafe.staff().await;
    let guest = cafe.guest_at("4").await;
    let round = cafe.order(&guest).await;
    let left = cafe.fill(&guest, &[(cafe.nasi, 1)]).await;
    let there = party(&cafe, &staff, "4").await;
    let early = act(&cafe, &staff, &there, "close", json!({})).await;
    assert_eq!(
        (&early.body["code"], &early.body["field"]),
        (&json!("rule_violation"), &json!("open_orders"))
    );
    serve(&cafe, &staff, &round).await;
    assert_eq!(act(&cafe, &staff, &there, "close", json!({})).await.status, StatusCode::NO_CONTENT);

    // At home, an hour later.
    for (method, path, body) in [
        ("GET", SEAT, None),
        ("GET", BASKET, None),
        ("GET", "/api/guest/rounds", None),
        ("POST", "/api/guest/service-requests", Some(json!({ "kind": "water" }))),
        ("POST", "/api/guest/ai/messages", Some(json!({ "message": "hi", "language": "en" }))),
    ] {
        let reply = cafe.call(&guest, method, path, body).await;
        assert_eq!(reply.status, StatusCode::UNAUTHORIZED, "{method} {path}");
        assert_eq!(reply.body["code"], "session_closed");
    }
    assert_eq!(cafe.send(&guest, "from-home-1", &left).await.body["code"], "session_closed");
    assert_eq!(cafe.put(&guest, Uuid::now_v7(), cafe.nasi, 1).await.body["code"], "session_closed");

    assert_eq!(state_of(&cafe, &staff, "4").await, "cleaning");
    assert_eq!(act(&cafe, &staff, &there, "close", json!({})).await.status, StatusCode::CONFLICT);
    // The next guests start with an empty basket and no orders.
    let next = cafe.guest_at("4").await;
    assert_eq!(lines(&cafe.get(&next, BASKET).await), 0);
    assert_eq!(cafe.get(&next, "/api/guest/rounds").await, json!([]));
    assert_eq!(state_of(&cafe, &staff, "4").await, "vacant", "somebody sits there again");
}

#[tokio::test]
async fn the_owner_can_turn_the_cleaning_step_off() {
    let cafe = cafe().await;
    let staff = cafe.staff().await;
    let mut settings = cafe.get(&staff, "/api/admin/settings").await;
    settings["cleaningStep"] = json!(false);
    cafe.call(&staff, "PUT", "/api/admin/settings", Some(settings)).await;
    cafe.guest_at("4").await;
    let there = party(&cafe, &staff, "4").await;
    act(&cafe, &staff, &there, "close", json!({})).await;
    assert_eq!(state_of(&cafe, &staff, "4").await, "vacant");
}

#[tokio::test]
async fn two_phones_fill_one_basket() {
    let cafe = cafe().await;
    let (mei, ben) = (cafe.guest_at("4").await, cafe.guest_at("4").await);
    let nasi = cafe.fill(&mei, &[(cafe.nasi, 2)]).await[0];
    let laksa = cafe.fill(&ben, &[(cafe.laksa, 1)]).await[0];
    let basket = cafe.get(&mei, BASKET).await;
    assert_eq!((lines(&basket), &basket["totals"]["netSen"]), (2, &json!(2 * 1890 + 1650)));
    assert_eq!(basket["myTotals"]["netSen"], 2 * 1890);
    assert_eq!(
        (&basket["lines"][0]["isMine"], &basket["lines"][1]["isMine"]),
        (&json!(true), &json!(false))
    );

    // Only your own lines can change.
    assert_eq!(cafe.put(&mei, laksa, cafe.laksa, 9).await.status, StatusCode::NOT_FOUND);
    let path = format!("{BASKET}/lines/{laksa}");
    assert_eq!(lines(&cafe.call(&mei, "DELETE", &path, None).await.body), 2);
    // Asking for "three" twice is still three.
    cafe.put(&mei, nasi, cafe.nasi, 3).await;
    let basket = cafe.put(&mei, nasi, cafe.nasi, 3).await.body;
    assert_eq!(basket["lines"][0]["quantity"], 3);
    assert_eq!(lines(&cafe.call(&ben, "DELETE", &path, None).await.body), 1);
    for quantity in [0, 51] {
        assert_eq!(cafe.put(&mei, nasi, cafe.nasi, quantity).await.body["code"], "rule_violation");
    }

    let name = Some(json!({ "nickname": " Mei " }));
    cafe.call(&mei, "PUT", "/api/guest/nickname", name).await;
    assert_eq!(cafe.get(&ben, SEAT).await["guests"][0]["nickname"], "Mei");
}

#[tokio::test]
async fn basket_sends_once() {
    let cafe = cafe().await;
    let (mei, ben) = (cafe.guest_at("4").await, cafe.guest_at("4").await);
    let mut all = cafe.fill(&mei, &[(cafe.nasi, 1)]).await;
    all.extend(cafe.fill(&ben, &[(cafe.laksa, 1)]).await);
    let (first, second) =
        tokio::join!(cafe.send(&mei, "mei-sends-1", &all), cafe.send(&ben, "ben-sends-1", &all));
    let mut statuses = [first.status, second.status];
    statuses.sort_unstable();
    assert_eq!(statuses, [StatusCode::CREATED, StatusCode::CONFLICT]);
    let (won, lost) =
        if first.status == StatusCode::CREATED { (first, second) } else { (second, first) };
    assert_eq!(lost.body["code"], "basket_already_sent");
    assert_eq!(won.body["lines"].as_array().unwrap().len(), 2);
    let rounds = cafe.get(&ben, "/api/guest/rounds").await;
    assert_eq!(rounds.as_array().unwrap().len(), 1);
}

#[tokio::test]
async fn sending_only_your_own_leaves_the_rest() {
    let cafe = cafe().await;
    let (mei, ben) = (cafe.guest_at("4").await, cafe.guest_at("4").await);
    let mine = cafe.fill(&mei, &[(cafe.nasi, 1)]).await;
    let theirs = cafe.fill(&ben, &[(cafe.laksa, 1)]).await;
    let round = cafe.send(&mei, "only-mine-1", &mine).await.body;
    assert_eq!(round["lines"][0]["name"], "Nasi Lemak");
    let basket = cafe.get(&ben, BASKET).await;
    assert_eq!((lines(&basket), &basket["lines"][0]["id"]), (1, &json!(theirs[0])));
    // Mei tapped + at that same moment. It must not order the dish again.
    let path = format!("{BASKET}/lines/{}", mine[0]);
    let more = json!({ "dishId": cafe.nasi, "quantity": 2, "isNew": false });
    let late = cafe.call(&mei, "PUT", &path, Some(more)).await;
    assert_eq!(late.status, StatusCode::NOT_FOUND);
    // Ben's screen was a moment behind. What is left of his view goes out.
    let both = [mine[0], theirs[0]];
    let round = cafe.send(&ben, "the-rest-1", &both).await.body;
    assert_eq!(round["lines"].as_array().unwrap().len(), 1);
}

#[tokio::test]
async fn a_party_moves_with_its_orders_basket_and_phones() {
    let cafe = cafe().await;
    let staff = cafe.staff().await;
    let guest = cafe.guest_at("4").await;
    cafe.order(&guest).await;
    cafe.fill(&guest, &[(cafe.nasi, 1)]).await;
    let there = party(&cafe, &staff, "4").await;
    let nine = json!({ "tableId": cafe.table("9").await.id.0 });
    let moved = act(&cafe, &staff, &there, "move", nine.clone()).await;
    assert_eq!(moved.status, StatusCode::NO_CONTENT, "{}", moved.body);

    assert_eq!(cafe.get(&guest, SEAT).await["tableLabel"], "9");
    assert_eq!(lines(&cafe.get(&guest, BASKET).await), 1);
    assert_eq!(cafe.get(&guest, "/api/guest/rounds").await[0]["tableLabel"], "9");
    assert_eq!(cafe.get(&staff, "/api/rounds").await["rounds"][0]["tableLabel"], "9");
    assert_eq!(cafe.order(&guest).await["tableLabel"], "9");
    assert_eq!(state_of(&cafe, &staff, "4").await, "cleaning");
    assert_eq!(party(&cafe, &staff, "9").await["id"], there["id"]);

    cafe.guest_at("5").await;
    let five = party(&cafe, &staff, "5").await;
    assert_eq!(act(&cafe, &staff, &five, "move", nine).await.body["code"], "table_taken");
}

#[tokio::test]
async fn merged_tables_share_one_bill_and_one_basket() {
    let cafe = cafe().await;
    let staff = cafe.staff().await;
    let (mei, ben) = (cafe.guest_at("4").await, cafe.guest_at("5").await);
    cafe.order(&mei).await;
    cafe.order(&ben).await;
    cafe.fill(&ben, &[(cafe.laksa, 1)]).await;
    let (four, five) = (party(&cafe, &staff, "4").await, party(&cafe, &staff, "5").await);
    let merged = act(&cafe, &staff, &four, "merge", json!({ "fromId": five["id"] })).await;
    assert_eq!(merged.status, StatusCode::NO_CONTENT, "{}", merged.body);

    let both = party(&cafe, &staff, "5").await;
    assert_eq!((&both["id"], &both["label"]), (&four["id"], &json!("4 + 5")));
    assert_eq!((&both["orders"], &both["guests"]), (&json!(2), &json!(2)));
    assert_eq!(both["totalSen"], 2 * (1890 + 1650));
    // Ben's phone follows by itself, with a number of its own.
    let seat = cafe.get(&ben, SEAT).await;
    assert_eq!((&seat["tableLabel"], &seat["guests"][1]["number"]), (&json!("4 + 5"), &json!(2)));
    assert_eq!(lines(&cafe.get(&mei, BASKET).await), 1);
    assert_eq!(cafe.get(&ben, "/api/guest/rounds").await.as_array().unwrap().len(), 2);
    // A new phone at table 5 joins the shared bill, and no second one opens.
    let late = cafe.guest_at("5").await;
    assert_eq!(cafe.get(&late, SEAT).await["tableLabel"], "4 + 5");
    assert_eq!(cafe.get(&staff, FLOOR).await["parties"].as_array().unwrap().len(), 1);
}

#[tokio::test]
async fn a_paid_table_can_not_be_merged() {
    let cafe = cafe().await;
    let staff = cafe.staff().await;
    let round = cafe.order(&cafe.guest_at("4").await).await;
    cafe.guest_at("5").await;
    let id: Uuid = serde_json::from_value(round["id"].clone()).unwrap();
    let session = cafe.db.session().await.unwrap();
    let paid = Payment {
        id: PaymentId::generate(),
        round: Some(RoundId(id)),
        method: "cash".into(),
        amount: domain::MoneySen::new(100),
        business_date: domain::BusinessDate::from_date(chrono::Utc::now().date_naive()),
        created_at: chrono::Utc::now(),
    };
    use application::UnitOfWork;
    session.payments().insert(cafe.outlet, &paid).await.unwrap();
    let (four, five) = (party(&cafe, &staff, "4").await, party(&cafe, &staff, "5").await);
    let reply = act(&cafe, &staff, &five, "merge", json!({ "fromId": four["id"] })).await;
    assert_eq!(
        (reply.status, &reply.body["field"]),
        (StatusCode::UNPROCESSABLE_ENTITY, &json!("already_paid"))
    );
    assert_eq!(party(&cafe, &staff, "4").await["label"], "4");
}

/// The race from the requirements, many times over: whichever comes first,
/// the order appears once, on the merged bill.
#[tokio::test]
async fn send_during_merge() {
    for attempt in 0..12 {
        let cafe = cafe().await;
        let staff = cafe.staff().await;
        cafe.guest_at("4").await;
        let ben = cafe.guest_at("5").await;
        let basket = cafe.fill(&ben, &[(cafe.laksa, 2)]).await;
        let (four, five) = (party(&cafe, &staff, "4").await, party(&cafe, &staff, "5").await);
        let (sent, merged) = tokio::join!(
            cafe.send(&ben, "during-merge", &basket),
            act(&cafe, &staff, &four, "merge", json!({ "fromId": five["id"] })),
        );
        assert_eq!(sent.status, StatusCode::CREATED, "{attempt}: {}", sent.body);
        assert_eq!(merged.status, StatusCode::NO_CONTENT, "{attempt}: {}", merged.body);
        let board = cafe.get(&staff, "/api/rounds").await;
        assert_eq!(board["rounds"].as_array().unwrap().len(), 1);
        assert_eq!(board["rounds"][0]["tableLabel"], "4 + 5");
        assert_eq!(board["rounds"][0]["sessionId"], four["id"]);
        assert_eq!(lines(&cafe.get(&ben, BASKET).await), 0);
    }
}

#[tokio::test]
async fn a_split_adds_up_to_the_old_bill() {
    let cafe = cafe().await;
    let staff = cafe.staff().await;
    let guest = cafe.guest_at("4").await;
    let first = cafe.order(&guest).await;
    let sent = cafe.fill(&guest, &[(cafe.nasi, 3)]).await;
    let second = cafe.send(&guest, "second-round", &sent).await.body;
    let there = party(&cafe, &staff, "4").await;
    assert_eq!(there["totalSen"], 1890 + 1650 + 3 * 1890);

    // The Laksa, and one of the three Nasi Lemak.
    let picks = json!([
        { "lineId": first["lines"][1]["id"], "quantity": 1 },
        { "lineId": second["lines"][0]["id"], "quantity": 1 },
    ]);
    let to = json!({ "tableId": cafe.table("9").await.id.0 });
    let split = act(&cafe, &staff, &there, "split", json!({ "lines": picks, "to": to })).await;
    assert_eq!(
        (split.status, &split.body["label"]),
        (StatusCode::CREATED, &json!("9")),
        "{}",
        split.body
    );
    let (old, new) = (party(&cafe, &staff, "4").await, party(&cafe, &staff, "9").await);
    assert_eq!(new["totalSen"], 1650 + 1890);
    assert_eq!(old["totalSen"].as_i64().unwrap() + 3540, there["totalSen"].as_i64().unwrap());

    let path = format!("/api/sessions/{}", new["id"].as_str().unwrap());
    let detail = cafe.get(&staff, &path).await;
    let mut numbers: Vec<i64> = detail["rounds"]
        .as_array()
        .unwrap()
        .iter()
        .map(|r| r["orderNumber"].as_i64().unwrap())
        .collect();
    numbers.sort_unstable();
    assert_eq!(numbers, [3, 4], "an order number is never used twice");
    assert_eq!(detail["totals"]["netSen"], 3540);

    // Everything that is left, as a takeaway: whole orders keep their number.
    let path = format!("/api/sessions/{}", old["id"].as_str().unwrap());
    let rest = cafe.get(&staff, &path).await;
    let picks: Vec<Value> = rest["rounds"]
        .as_array()
        .unwrap()
        .iter()
        .flat_map(|r| r["lines"].as_array().unwrap())
        .map(|line| json!({ "lineId": line["id"], "quantity": line["quantity"] }))
        .collect();
    let bag = act(
        &cafe,
        &staff,
        &old,
        "split",
        json!({ "lines": picks, "to": { "tableId": null, "name": "Ahmad" } }),
    )
    .await;
    assert_eq!(bag.body["label"], "Ahmad", "{}", bag.body);
    assert_eq!(party(&cafe, &staff, "4").await["totalSen"], 0);

    for bad in [json!([]), json!([{ "lineId": Uuid::now_v7(), "quantity": 1 }])] {
        let reply =
            act(&cafe, &staff, &new, "split", json!({ "lines": bad, "to": { "tableId": null } }))
                .await;
        assert_eq!(reply.body["code"], "rule_violation");
    }
}

#[tokio::test]
async fn asking_twice_rings_once() {
    let cafe = cafe().await;
    let staff = cafe.staff().await;
    let (mei, ben) = (cafe.guest_at("4").await, cafe.guest_at("4").await);
    let ask = async |who, kind: &str| {
        let body = Some(json!({ "kind": kind }));
        cafe.call(who, "POST", "/api/guest/service-requests", body).await.status
    };
    for (who, kind) in [(&mei, "water"), (&ben, "water"), (&mei, "bill")] {
        assert_eq!(ask(who, kind).await, StatusCode::NO_CONTENT);
    }
    assert_eq!(ask(&mei, "massage").await, StatusCode::BAD_REQUEST);
    let floor = cafe.get(&staff, FLOOR).await;
    let requests = floor["requests"].as_array().unwrap();
    assert_eq!(requests.len(), 2, "two phones, one glass of water: {floor}");
    assert_eq!((&requests[0]["kind"], &requests[0]["tableLabel"]), (&json!("water"), &json!("4")));
    assert_eq!(party(&cafe, &staff, "4").await["status"], "bill_requested");

    let path = format!("/api/service-requests/{}/acknowledge", requests[0]["id"].as_str().unwrap());
    for _ in 0..2 {
        assert_eq!(cafe.call(&staff, "POST", &path, None).await.status, StatusCode::NO_CONTENT);
    }
    let seat = cafe.get(&ben, SEAT).await;
    assert_eq!(seat["requests"][0]["isAcknowledged"], true);
    assert_eq!(cafe.get(&staff, FLOOR).await["requests"].as_array().unwrap().len(), 1);
    // Ordering again means they are staying.
    cafe.order(&mei).await;
    assert_eq!(party(&cafe, &staff, "4").await["status"], "open");
}

#[tokio::test]
async fn staff_order_for_a_guest_without_a_phone() {
    let cafe = cafe().await;
    let (ben, _) = cafe.person("Ben", domain::Role::Waiter).await;
    let walk_in = Some(json!({ "tableId": null, "name": "Puan Siti" }));
    let opened = cafe.call(&ben, "POST", "/api/sessions", walk_in).await.body;
    let path = format!("/api/sessions/{}/rounds", opened["id"].as_str().unwrap());
    let order = async |key: &str| {
        let request = Request::builder().method("POST").uri(&path).header("idempotency-key", key);
        let body = json!({ "lines": [{ "dishId": cafe.nasi, "quantity": 2, "note": "Bungkus" }] });
        finish(cafe.raw(&ben, request, Some(body)).await).await
    };
    let first = order("walk-in-1").await;
    assert_eq!(first.status, StatusCode::CREATED, "{}", first.body);
    assert_eq!(
        (&first.body["tableLabel"], &first.body["source"]),
        (&json!("Puan Siti"), &json!("staff"))
    );
    assert_eq!(
        order("walk-in-1").await.body["id"],
        first.body["id"],
        "a second tap changes nothing"
    );
    let floor = cafe.get(&ben, FLOOR).await;
    assert_eq!(
        (&floor["parties"][0]["tableIds"], &floor["parties"][0]["totalSen"]),
        (&json!([]), &json!(3780))
    );
}

#[tokio::test]
async fn the_owner_sets_up_zones_and_tables() {
    let cafe = cafe().await;
    let owner = cafe.staff().await;
    let call = async |method: &str, path: &str, body: Value| {
        cafe.call(&owner, method, path, Some(body)).await
    };
    assert_eq!(
        call("POST", "/api/admin/zones", json!({ "name": "VIP" })).await.status,
        StatusCode::NO_CONTENT
    );
    let zones = cafe.get(&owner, FLOOR).await["zones"].clone();
    let vip = &zones[2];
    let add = json!({ "zoneId": vip["id"], "labels": ["VIP 1", "VIP 2", "vip 1", " "] });
    assert_eq!(call("POST", "/api/admin/tables", add).await.status, StatusCode::NO_CONTENT);
    let again = json!({ "zoneId": vip["id"], "labels": ["20", "4"] });
    assert_eq!(call("POST", "/api/admin/tables", again).await.body["code"], "duplicate");
    assert_eq!(
        cafe.get(&owner, FLOOR).await["tables"].as_array().unwrap().len(),
        14,
        "none of the two"
    );

    let one = cafe.table("VIP 1").await;
    let path = format!("/api/admin/tables/{}", one.id.0);
    let taken = json!({ "label": "VIP 2", "zoneId": vip["id"], "version": 1 });
    assert_eq!(call("PUT", &path, taken).await.body["code"], "duplicate");
    let renamed = json!({ "label": "Garden", "zoneId": zones[1]["id"], "version": 1 });
    assert_eq!(call("PUT", &path, renamed.clone()).await.status, StatusCode::NO_CONTENT);
    assert_eq!(call("PUT", &path, renamed).await.body["code"], "version_conflict");
    assert_eq!(cafe.key("Garden").await, one.qr_key, "the print still works");

    let zone = format!("/api/admin/zones/{}", vip["id"].as_str().unwrap());
    assert_eq!(call("DELETE", &zone, json!({})).await.body["field"], "zone_in_use");
    cafe.guest_at("VIP 2").await;
    let two = format!("/api/admin/tables/{}", cafe.table("VIP 2").await.id.0);
    assert_eq!(call("DELETE", &two, json!({})).await.body["code"], "table_taken");
    let there = party(&cafe, &owner, "VIP 2").await;
    act(&cafe, &owner, &there, "close", json!({})).await;
    assert_eq!(call("DELETE", &two, json!({})).await.status, StatusCode::NO_CONTENT);
    assert_eq!(call("DELETE", &zone, json!({})).await.status, StatusCode::NO_CONTENT);
    assert_eq!(cafe.get(&owner, FLOOR).await["zones"].as_array().unwrap().len(), 2);
}
