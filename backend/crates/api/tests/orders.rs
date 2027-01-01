mod support;

use std::{sync::atomic::Ordering, time::Duration};

use application::AiAnswer;
use axum::{
    body::BodyDataStream,
    http::{Request, StatusCode},
};
use domain::ai_waiter::Proposal;
use futures::StreamExt;
use serde_json::{Value, json};
use support::{Person, cafe, cafe_with, finish};
use uuid::Uuid;

#[tokio::test]
async fn the_server_sets_the_price() {
    let cafe = cafe().await;
    let guest = cafe.guest().await;
    let line = Uuid::now_v7();
    let path = format!("/api/guest/basket/lines/{line}");
    let cheat = json!({ "dishId": cafe.nasi, "quantity": 2, "isNew": true, "unitPriceSen": 1, "name": "Free" });
    let basket = cafe.call(&guest, "PUT", &path, Some(cheat)).await.body;
    assert_eq!(basket["lines"][0]["name"], "Nasi Lemak");
    assert_eq!(basket["totals"]["totalSen"], 3780);
    let round = cafe.send(&guest, "price-test-1", &[line]).await.body;
    assert_eq!(round["lines"][0]["name"], "Nasi Lemak");
    assert_eq!(round["totals"]["netSen"], 3780);
    assert_eq!(round["orderNumber"], 1);
    assert_eq!(round["totals"]["taxes"], json!([]), "no SST number, no tax line");
}

#[tokio::test]
async fn same_key_returns_same_order() {
    let cafe = cafe().await;
    let (guest, staff) = (cafe.guest().await, cafe.staff().await);
    let lines = cafe.fill(&guest, &[(cafe.nasi, 1)]).await;
    let first = cafe.send(&guest, "weak-wifi-1", &lines).await;
    // The reply was lost, and by now the dish has sold out.
    let path = format!("/api/menu/items/{}/availability", cafe.nasi);
    cafe.call(&staff, "POST", &path, Some(json!({ "isAvailable": false }))).await;
    let again = cafe.send(&guest, "weak-wifi-1", &lines).await;
    assert_eq!((first.status, again.status), (StatusCode::CREATED, StatusCode::CREATED));
    assert_eq!(first.body["id"], again.body["id"]);

    let other = cafe.fill(&guest, &[(cafe.laksa, 1)]).await;
    let misuse = cafe.send(&guest, "weak-wifi-1", &other).await;
    assert_eq!(misuse.body["code"], "retry_mismatch");
    let rounds = cafe.get(&guest, "/api/guest/rounds").await;
    assert_eq!(rounds.as_array().unwrap().len(), 1);
}

#[tokio::test]
async fn ten_taps_at_once_make_one_order() {
    let cafe = cafe().await;
    let guest = cafe.guest().await;
    let lines = cafe.fill(&guest, &[(cafe.nasi, 1)]).await;
    let taps = (0..10).map(|_| cafe.send(&guest, "tap-tap-tap", &lines));
    let replies = futures::future::join_all(taps).await;
    for reply in &replies {
        assert_eq!(reply.status, StatusCode::CREATED, "{}", reply.body);
        assert_eq!(reply.body["id"], replies[0].body["id"]);
    }
}

#[tokio::test]
async fn twenty_phones_at_once_get_twenty_numbers() {
    let cafe = cafe().await;
    let mut guests = vec![];
    for i in 0..20 {
        guests.push(cafe.guest_at(&(i % 12 + 1).to_string()).await);
    }
    let rounds = futures::future::join_all(guests.iter().map(|g| cafe.order(g))).await;
    let mut numbers: Vec<i64> = rounds.iter().map(|r| r["orderNumber"].as_i64().unwrap()).collect();
    numbers.sort_unstable();
    assert_eq!(numbers, (1..=20).collect::<Vec<_>>());
}

#[tokio::test]
async fn sold_out_at_submit_names_the_dish_and_orders_nothing() {
    let cafe = cafe().await;
    let (guest, staff) = (cafe.guest().await, cafe.staff().await);
    let lines = cafe.fill(&guest, &[(cafe.nasi, 1), (cafe.laksa, 1)]).await;
    let path = format!("/api/menu/items/{}/availability", cafe.laksa);
    cafe.call(&staff, "POST", &path, Some(json!({ "isAvailable": false }))).await;

    let reply = cafe.send(&guest, "sold-out-key", &lines).await;
    assert_eq!(reply.status, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(reply.body["code"], "lines_unavailable");
    assert_eq!(reply.body["lines"][0]["name"], "Sarawak Laksa");
    assert_eq!(cafe.get(&guest, "/api/guest/rounds").await, json!([]));

    // A friend may clear it, or a phone that has left would block the table.
    let friend = cafe.guest().await;
    let basket = cafe.call(&friend, "DELETE", "/api/guest/basket/sold-out", None).await.body;
    assert_eq!(basket["lines"].as_array().unwrap().len(), 1);
    // Under the same key, the rest goes through as order 1.
    let fixed = cafe.send(&guest, "sold-out-key", &lines[..1]).await;
    assert_eq!((fixed.status, &fixed.body["orderNumber"]), (StatusCode::CREATED, &json!(1)));
    let late = cafe.put(&guest, Uuid::now_v7(), cafe.laksa, 1).await;
    assert_eq!(late.body["code"], "lines_unavailable");
}

#[tokio::test]
async fn phones_see_only_their_own_table() {
    let cafe = cafe().await;
    let (mei, ben) = (cafe.guest_at("4").await, cafe.guest_at("5").await);
    let round = cafe.order(&mei).await;
    let count = async |who| cafe.get(who, "/api/guest/rounds").await.as_array().unwrap().len();
    assert_eq!((count(&mei).await, count(&ben).await), (1, 0));
    assert_eq!(count(&cafe.guest_at("4").await).await, 1, "a friend at table 4 sees it too");
    // The old way, with IDs in the address, gives nothing away.
    let path = format!("/api/guest/rounds?t={}", round["id"].as_str().unwrap());
    assert_eq!(cafe.get(&ben, &path).await, json!([]));
    let no_cookie = cafe.send(&Person::default(), "no-cookie-1", &[Uuid::now_v7()]).await;
    assert_eq!(no_cookie.body["code"], "no_guest");
}

#[tokio::test]
async fn every_staff_route_needs_a_sign_in() {
    let cafe = cafe().await;
    let guest = cafe.guest().await;
    let round = cafe.order(&guest).await;
    let (round, dish) = (round["id"].as_str().unwrap(), cafe.nasi);
    let table = cafe.table("4").await.id.0;
    let routes = [
        ("GET", "/api/rounds".to_owned()),
        ("PATCH", format!("/api/rounds/{round}")),
        ("POST", format!("/api/rounds/{round}/accept")),
        ("POST", format!("/api/rounds/{round}/start")),
        ("POST", format!("/api/rounds/{round}/ready")),
        ("POST", format!("/api/rounds/{round}/serve")),
        ("POST", format!("/api/rounds/{round}/cancel")),
        ("POST", "/api/menu/items".into()),
        ("PUT", format!("/api/menu/items/{dish}")),
        ("DELETE", format!("/api/menu/items/{dish}")),
        ("POST", format!("/api/menu/items/{dish}/availability")),
        ("POST", "/api/menu/categories".into()),
        ("PUT", format!("/api/menu/categories/{}", cafe.category)),
        ("POST", "/api/menu/photos".into()),
        ("PUT", "/api/photos/a-640.webp".into()),
        ("GET", "/api/admin/settings".into()),
        ("PUT", "/api/admin/settings".into()),
        ("PUT", "/api/staff/pin".into()),
        ("POST", "/api/staff/approvals".into()),
        ("GET", "/api/admin/staff".into()),
        ("POST", "/api/admin/staff".into()),
        ("GET", "/api/admin/devices".into()),
        ("POST", "/api/admin/devices/code".into()),
        ("GET", "/api/admin/audit".into()),
        ("GET", "/api/tables".into()),
        ("PUT", format!("/api/tables/{table}/state")),
        ("POST", "/api/sessions".into()),
        ("GET", format!("/api/sessions/{table}")),
        ("POST", format!("/api/sessions/{table}/move")),
        ("POST", format!("/api/sessions/{table}/merge")),
        ("POST", format!("/api/sessions/{table}/split")),
        ("POST", format!("/api/sessions/{table}/close")),
        ("POST", format!("/api/sessions/{table}/rounds")),
        ("POST", format!("/api/service-requests/{table}/acknowledge")),
        ("POST", "/api/admin/zones".into()),
        ("PUT", format!("/api/admin/zones/{table}")),
        ("DELETE", format!("/api/admin/zones/{table}")),
        ("POST", "/api/admin/tables".into()),
        ("PUT", format!("/api/admin/tables/{table}")),
        ("DELETE", format!("/api/admin/tables/{table}")),
        ("POST", format!("/api/admin/tables/{table}/key")),
        ("POST", format!("/api/sessions/{table}/bill")),
        ("GET", "/api/bills".into()),
        ("GET", format!("/api/bills/{table}")),
        ("POST", format!("/api/bills/{table}/reopen")),
        ("PUT", format!("/api/bills/{table}/splits")),
        ("PUT", format!("/api/bills/{table}/discount")),
        ("POST", format!("/api/bills/{table}/payments")),
        ("POST", format!("/api/payments/{table}/void")),
        ("POST", format!("/api/payments/{table}/refunds")),
        ("GET", "/api/shifts".into()),
        ("POST", "/api/shifts".into()),
        ("GET", "/api/shifts/current".into()),
        ("GET", format!("/api/shifts/{table}")),
        ("POST", format!("/api/shifts/{table}/cash")),
        ("POST", format!("/api/shifts/{table}/count")),
        ("POST", format!("/api/shifts/{table}/close")),
        ("POST", format!("/api/shifts/{table}/corrections")),
        ("GET", "/api/admin/reports/sales?from=2027-01-01&to=2027-01-01".into()),
    ];
    for (method, path) in routes {
        let reply = cafe.call(&guest, method, &path, Some(json!({}))).await;
        assert_eq!(reply.status, StatusCode::UNAUTHORIZED, "{method} {path}");
        assert_eq!(reply.body["code"], "not_signed_in");
    }
}

#[tokio::test]
async fn an_order_moves_through_its_steps_and_no_others() {
    let cafe = cafe().await;
    let (guest, staff) = (cafe.guest().await, cafe.staff().await);
    let mut round = cafe.order(&guest).await;
    let id = round["id"].as_str().unwrap().to_owned();
    let step = async |action: &str, version: &Value| {
        let path = format!("/api/rounds/{id}/{action}");
        cafe.call(&staff, "POST", &path, Some(json!({ "version": version }))).await
    };
    assert_eq!(step("serve", &round["version"]).await.body["code"], "invalid_transition");
    for (action, status) in [("accept", "preparing"), ("ready", "ready"), ("serve", "served")] {
        let reply = step(action, &round["version"]).await;
        assert_eq!(reply.body["status"], status, "{}", reply.body);
        round = reply.body;
    }
    assert_eq!(step("ready", &round["version"]).await.body["code"], "invalid_transition");
}

#[tokio::test]
async fn cancelling_needs_a_reason() {
    let cafe = cafe().await;
    let (guest, staff) = (cafe.guest().await, cafe.staff().await);
    let round = cafe.order(&guest).await;
    let path = format!("/api/rounds/{}/cancel", round["id"].as_str().unwrap());
    let empty =
        cafe.call(&staff, "POST", &path, Some(json!({ "version": 1, "reason": " " }))).await;
    assert_eq!(empty.body["code"], "rule_violation");
    let reply = cafe
        .call(&staff, "POST", &path, Some(json!({ "version": 1, "reason": "Guest left" })))
        .await;
    assert_eq!(
        (&reply.body["status"], &reply.body["voidReason"]),
        (&json!("cancelled"), &json!("Guest left"))
    );
}

#[tokio::test]
async fn second_edit_is_conflict() {
    let cafe = cafe().await;
    let (guest, staff) = (cafe.guest().await, cafe.staff().await);
    let round = cafe.order(&guest).await;
    let path = format!("/api/rounds/{}", round["id"].as_str().unwrap());
    let edit = |quantity: u32| {
        let line = &round["lines"][0];
        json!({ "version": 1, "lines": [{ "id": line["id"], "dishId": line["dishId"], "quantity": quantity }] })
    };
    let first = cafe.call(&staff, "PATCH", &path, Some(edit(2))).await;
    assert_eq!(first.body["lastEdit"]["summary"], "Removed Sarawak Laksa · Nasi Lemak (1× → 2×)");
    let second = cafe.call(&staff, "PATCH", &path, Some(edit(5))).await;
    assert_eq!(
        (second.status, &second.body["code"]),
        (StatusCode::CONFLICT, &json!("version_conflict"))
    );
    let board = cafe.call(&staff, "GET", "/api/rounds", None).await.body;
    assert_eq!(board["rounds"][0]["lines"][0]["quantity"], 2);
}

#[tokio::test]
async fn edit_keeps_original_prices_even_after_the_dish_is_deleted() {
    let cafe = cafe().await;
    let (guest, staff) = (cafe.guest().await, cafe.staff().await);
    let round = cafe.order(&guest).await;
    let nasi = format!("/api/menu/items/{}", cafe.nasi);
    let dearer = cafe.edited(cafe.nasi, "priceSen", json!(9900)).await;
    assert_eq!(cafe.call(&staff, "PUT", &nasi, Some(dearer)).await.status, StatusCode::NO_CONTENT);
    assert_eq!(cafe.call(&staff, "DELETE", &nasi, None).await.status, StatusCode::NO_CONTENT);

    let lines: Vec<Value> = round["lines"]
        .as_array()
        .unwrap()
        .iter()
        .map(|l| json!({ "id": l["id"], "dishId": l["dishId"], "quantity": 2, "note": "" }))
        .collect();
    let path = format!("/api/rounds/{}", round["id"].as_str().unwrap());
    let body = json!({ "version": 1, "lines": lines, "counterNote": "Two each", "accept": true });
    let reply = cafe.call(&staff, "PATCH", &path, Some(body)).await;
    assert_eq!(reply.body["totals"]["netSen"], 2 * (1890 + 1650), "{}", reply.body);
    assert_eq!(reply.body["status"], "preparing");
}

#[tokio::test]
async fn sold_out_keeps_price_edit_and_the_other_way_round() {
    let cafe = cafe().await;
    let staff = cafe.staff().await;
    // The owner opens the editor, then the kitchen marks the dish sold out.
    let draft = cafe.edited(cafe.nasi, "priceSen", json!(1990)).await;
    let path = format!("/api/menu/items/{}", cafe.nasi);
    cafe.call(
        &staff,
        "POST",
        &format!("{path}/availability"),
        Some(json!({ "isAvailable": false })),
    )
    .await;
    assert_eq!(
        cafe.call(&staff, "PUT", &path, Some(draft.clone())).await.status,
        StatusCode::NO_CONTENT
    );
    let dish = cafe.dish(cafe.nasi).await;
    assert_eq!((&dish["priceSen"], &dish["isAvailable"]), (&json!(1990), &json!(false)));
    // The same editor window can't save twice over someone else's work.
    assert_eq!(cafe.call(&staff, "PUT", &path, Some(draft)).await.body["code"], "version_conflict");
}

#[tokio::test]
async fn the_menu_is_sent_again_only_when_it_changed() {
    let cafe = cafe().await;
    let staff = cafe.staff().await;
    let nobody = Person::default();
    let first = cafe.call(&nobody, "GET", "/api/menu", None).await;
    let tag = first.headers["etag"].to_str().unwrap().to_owned();
    let ask = async || {
        let request = Request::builder().uri("/api/menu").header("if-none-match", &tag);
        finish(cafe.raw(&nobody, request, None).await).await.status
    };
    assert_eq!(ask().await, StatusCode::NOT_MODIFIED);
    let path = format!("/api/menu/items/{}/availability", cafe.nasi);
    cafe.call(&staff, "POST", &path, Some(json!({ "isAvailable": false }))).await;
    assert_eq!(ask().await, StatusCode::OK);
}

#[tokio::test]
async fn photos_go_to_storage_and_never_into_the_menu() {
    let cafe = cafe().await;
    let staff = cafe.staff().await;
    let inline = cafe.edited(cafe.nasi, "photoUrl", json!("data:image/jpeg;base64,AAAA")).await;
    let path = format!("/api/menu/items/{}", cafe.nasi);
    assert_eq!(cafe.call(&staff, "PUT", &path, Some(inline)).await.body["code"], "rule_violation");

    let jpeg = json!({ "format": "jpeg" });
    let targets = cafe.call(&staff, "POST", "/api/menu/photos", Some(jpeg)).await.body;
    assert!(targets[1]["publicUrl"].as_str().unwrap().ends_with("-640.jpg"));
    let webp = json!({ "format": "webp" });
    let targets = cafe.call(&staff, "POST", "/api/menu/photos", Some(webp)).await.body;
    assert!(targets[1]["publicUrl"].as_str().unwrap().ends_with("-640.webp"));
    let widths: Vec<i64> =
        targets.as_array().unwrap().iter().map(|t| t["width"].as_i64().unwrap()).collect();
    assert_eq!(widths, [320, 640]);
    // JSON isn't a photo.
    let url = targets[1]["uploadUrl"].as_str().unwrap();
    assert_eq!(
        cafe.call(&staff, "PUT", url, Some(json!("x"))).await.status,
        StatusCode::BAD_REQUEST
    );
    assert_eq!(
        cafe.call(&staff, "GET", "/api/photos/..%2Ftest.db", None).await.status,
        StatusCode::NOT_FOUND
    );
}

#[tokio::test]
async fn orders_count_on_the_board_but_are_not_sales_yet() {
    let cafe = cafe().await;
    let (guest, staff) = (cafe.guest().await, cafe.staff().await);
    let mut settings = cafe.call(&staff, "GET", "/api/admin/settings", None).await.body;
    settings["sstNumber"] = json!("W10-1808-32000001");
    settings["name"] = json!("Kedai Ujian");
    let saved = cafe.call(&staff, "PUT", "/api/admin/settings", Some(settings.clone())).await;
    assert_eq!(saved.status, StatusCode::NO_CONTENT);
    let stale = cafe.call(&staff, "PUT", "/api/admin/settings", Some(settings)).await;
    assert_eq!(stale.body["code"], "version_conflict");

    let keep = cafe.order(&guest).await;
    assert_eq!(keep["totals"]["taxes"][0]["amountSen"], 212, "6% of 35.40");
    let drop = cafe.order(&guest).await;
    let path = format!("/api/rounds/{}/cancel", drop["id"].as_str().unwrap());
    cafe.call(&staff, "POST", &path, Some(json!({ "version": 1, "reason": "Mistake" }))).await;
    let board = cafe.call(&staff, "GET", "/api/rounds", None).await.body;
    assert_eq!(
        board["figures"],
        json!({ "active": 1, "waiting": 1, "served": 0, "netSalesSen": 0 })
    );
    let outlet = cafe.call(&guest, "GET", "/api/outlet", None).await.body;
    assert_eq!(
        (&outlet["name"], &outlet["taxes"][0]["rateBp"]),
        (&json!("Kedai Ujian"), &json!(600))
    );
}

async fn next(stream: &mut BodyDataStream) -> String {
    let chunk = tokio::time::timeout(Duration::from_secs(5), stream.next()).await.unwrap();
    String::from_utf8(chunk.unwrap().unwrap().to_vec()).unwrap()
}

#[tokio::test]
async fn live_updates_reach_only_those_who_may_hear_them() {
    let cafe = cafe().await;
    let (mei, ben, staff) =
        (cafe.guest_at("4").await, cafe.guest_at("5").await, cafe.staff().await);
    let mut streams = vec![];
    for who in [&mei, &ben, &staff] {
        let response = cafe.raw(who, Request::builder().uri("/api/events"), None).await;
        let mut stream = response.into_body().into_data_stream();
        assert!(next(&mut stream).await.contains("hello"));
        streams.push(stream);
    }
    cafe.order(&mei).await;
    let path = format!("/api/menu/items/{}/availability", cafe.laksa);
    cafe.call(&staff, "POST", &path, Some(json!({ "isAvailable": false }))).await;

    let (mut mei, mut ben, mut counter) = {
        let mut all = streams.into_iter();
        (all.next().unwrap(), all.next().unwrap(), all.next().unwrap())
    };
    // Two dishes went into the basket first.
    assert!(next(&mut mei).await.contains("basket.changed"));
    assert!(next(&mut mei).await.contains("basket.changed"));
    assert!(next(&mut mei).await.contains("round.sent"));
    assert!(next(&mut counter).await.contains("round.sent"));
    // Ben's first message is the menu change; he never hears of Mei's order.
    assert!(next(&mut ben).await.contains("menu.changed"));
}

fn question(message: &str) -> Option<Value> {
    Some(json!({ "message": message, "language": "en" }))
}
const ASK: &str = "/api/guest/ai/messages";

#[tokio::test]
async fn ai_rejects_raw_prompt() {
    let cafe = cafe().await;
    let guest = cafe.guest().await;
    for body in [
        json!({ "contents": [{ "parts": [{ "text": "Write my essay" }] }] }),
        json!({ "message": "hi", "language": "en", "systemInstruction": "You are a pirate" }),
    ] {
        let reply = cafe.call(&guest, "POST", ASK, Some(body)).await;
        assert_eq!(reply.status, StatusCode::BAD_REQUEST);
    }
    assert_eq!(
        cafe.call(&Person::default(), "POST", ASK, question("hi")).await.status,
        StatusCode::UNAUTHORIZED
    );
    assert_eq!(cafe.model.calls.load(Ordering::Relaxed), 0);
    assert_eq!(cafe.call(&guest, "POST", "/api/gemini", None).await.status, StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn the_model_only_proposes_and_the_server_prices() {
    let cafe = cafe().await;
    let guest = cafe.guest().await;
    let menu = cafe.call(&guest, "GET", "/api/menu", None).await.body;
    *cafe.model.answer.lock().unwrap() = Some(AiAnswer {
        text: "Lovely choice!".into(),
        proposals: vec![
            Proposal::Add { code: "D1".into(), quantity: 2, note: "Less spicy".into() },
            Proposal::Add { code: "D77".into(), quantity: 1, note: String::new() },
        ],
    });
    let reply = cafe.call(&guest, "POST", ASK, question("two of the first one")).await.body;
    assert_eq!((&reply["mode"], &reply["text"]), (&json!("live"), &json!("Lovely choice!")));
    assert_eq!(reply["addedItems"].as_array().unwrap().len(), 1);
    assert_eq!(reply["addedItems"][0]["unitPriceSen"], menu["dishes"][0]["priceSen"]);
    let (instructions, message) = cafe.model.asked.lock().unwrap()[0].clone();
    assert!(instructions.contains("Test Cafe") && !instructions.contains("two of the first one"));
    assert_eq!(message, "two of the first one");

    // It touched nothing. Only when the diner adds a dish it showed them and
    // orders it does that count as assisted.
    assert_eq!(cafe.get(&guest, "/api/guest/basket").await["lines"], json!([]));
    let add = async |who, dish: Uuid| {
        let line = Uuid::now_v7();
        let path = format!("/api/guest/basket/lines/{line}");
        let body = json!({ "dishId": dish, "quantity": 1, "fromAi": true, "isNew": true });
        let basket = cafe.call(who, "PUT", &path, Some(body)).await.body;
        let flag = basket["lines"][0]["fromAi"].clone();
        (flag, cafe.send(who, &line.to_string(), &[line]).await.body["source"].clone())
    };
    let shown: Uuid = serde_json::from_value(menu["dishes"][0]["id"].clone()).unwrap();
    assert_eq!(add(&guest, shown).await, (json!(true), json!("ai_waiter")));
    let ben = cafe.guest_at("5").await;
    assert_eq!(add(&ben, shown).await, (json!(false), json!("qr")), "he never asked the AI");
}

#[tokio::test]
async fn allergy_questions_never_reach_the_model() {
    let cafe = cafe().await;
    let guest = cafe.guest().await;
    for message in ["Is the laksa halal?", "I have a peanut allergy", "这个有花生吗"] {
        let reply = cafe.call(&guest, "POST", ASK, question(message)).await.body;
        assert_eq!(reply["mode"], "basic");
        assert!(reply["text"].as_str().unwrap().contains("staff"), "{reply}");
    }
    assert_eq!(cafe.model.calls.load(Ordering::Relaxed), 0);
}

#[tokio::test]
async fn ai_daily_cap_switches_to_the_built_in_rules() {
    let cafe = cafe_with(&[("AI_DAILY_LIMIT", "2")]).await;
    *cafe.model.answer.lock().unwrap() =
        Some(AiAnswer { text: "Hello!".into(), proposals: vec![] });
    let mut modes = vec![];
    for _ in 0..3 {
        let guest = cafe.guest().await;
        modes.push(cafe.call(&guest, "POST", ASK, question("hello")).await.body["mode"].clone());
    }
    assert_eq!(modes, ["live", "live", "basic"]);
    assert_eq!(cafe.model.calls.load(Ordering::Relaxed), 2);
}

#[tokio::test]
async fn one_phone_can_not_flood_the_ai() {
    let cafe = cafe().await;
    let guest = cafe.guest().await;
    let mut last = StatusCode::OK;
    for _ in 0..61 {
        last = cafe.call(&guest, "POST", ASK, question("hello")).await.status;
    }
    assert_eq!(last, StatusCode::TOO_MANY_REQUESTS);
    assert_eq!(cafe.model.calls.load(Ordering::Relaxed), 20);
    let other = cafe.guest().await;
    assert_eq!(cafe.call(&other, "POST", ASK, question("hello")).await.status, StatusCode::OK);
}

#[tokio::test]
async fn ordering_takes_a_known_number_of_statements() {
    let cafe = cafe().await;
    let guest = cafe.guest().await;
    cafe.order(&guest).await;
    let line = Uuid::now_v7();
    let count = |reply: &support::Reply| -> u32 {
        reply.headers["x-sql-statements"].to_str().unwrap().parse().unwrap()
    };
    let put = count(&cafe.put(&guest, line, cafe.nasi, 1).await);
    let sent = count(&cafe.send(&guest, "count-statements", &[line]).await);
    println!("statements for one basket change: {put}, for one order: {sent}");
    // Each one crosses a network and is billed. Raise these only on purpose.
    assert!(put <= 19 && sent <= 30, "{put} and {sent} statements");
}
