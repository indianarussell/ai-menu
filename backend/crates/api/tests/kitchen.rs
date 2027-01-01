//! Sizes, options, combos, portions, stations, the kitchen screen, and busy
//! or paused.

mod support;

use axum::http::StatusCode;
use domain::Role;
use serde_json::{Value, json};
use support::{Cafe, Person, Reply, cafe};
use uuid::Uuid;

const TICKETS: &str = "/api/kitchen/tickets";

fn ok(reply: &Reply) {
    assert!(reply.status.is_success(), "{} {}", reply.status, reply.body);
}

async fn post(cafe: &Cafe, who: &Person, path: &str, body: Value) -> Reply {
    cafe.call(who, "POST", path, Some(body)).await
}

fn choice(name: &str, price: i64) -> Value {
    json!({ "id": Uuid::now_v7(), "name": name, "priceSen": price, "isAvailable": true })
}

/// An option group on the Nasi Lemak. Returns the IDs of its choices.
async fn options(cafe: &Cafe, owner: &Person, min: u32, choices: &[(&str, i64)]) -> Vec<Value> {
    let choices: Vec<Value> = choices.iter().map(|(name, price)| choice(name, *price)).collect();
    let ids = choices.iter().map(|choice| choice["id"].clone()).collect();
    let body = json!({ "name": "Egg", "min": min, "max": 1, "choices": choices });
    let group = post(cafe, owner, "/api/menu/options", body).await;
    ok(&group);
    ok(&cafe.change_dish(owner, cafe.nasi, &[("optionGroupIds", json!([group.body["id"]]))]).await);
    ids
}

async fn screen_on(cafe: &Cafe, owner: &Person) {
    let mut settings = cafe.get(owner, "/api/admin/settings").await;
    settings["kitchenUsesScreen"] = json!(true);
    ok(&cafe.call(owner, "PUT", "/api/admin/settings", Some(settings)).await);
}

/// The Laksa is made at a new station called Bar.
async fn bar(cafe: &Cafe, owner: &Person) {
    ok(&post(cafe, owner, "/api/admin/stations", json!({ "name": "Bar" })).await);
    let menu = cafe.get(owner, "/api/menu").await;
    let station = menu["stations"][0]["id"].clone();
    ok(&cafe.change_dish(owner, cafe.laksa, &[("stationId", station)]).await);
}

async fn accept(cafe: &Cafe, staff: &Person, round: &Value) -> Value {
    let path = format!("/api/rounds/{}/accept", round["id"].as_str().unwrap());
    let reply = post(cafe, staff, &path, json!({ "version": round["version"] })).await;
    ok(&reply);
    reply.body
}

async fn tickets(cafe: &Cafe, staff: &Person) -> Vec<Value> {
    cafe.get(staff, TICKETS).await["tickets"].as_array().unwrap().clone()
}

async fn tap(cafe: &Cafe, staff: &Person, ticket: &Value, action: &str) -> Reply {
    let path = format!("{TICKETS}/{}/{action}", ticket["id"].as_str().unwrap());
    cafe.call(staff, "POST", &path, None).await
}

async fn status(cafe: &Cafe, staff: &Person, round: &Value) -> Value {
    let board = cafe.get(staff, "/api/rounds").await;
    let rounds = board["rounds"].as_array().unwrap();
    rounds.iter().find(|other| other["id"] == round["id"]).unwrap()["status"].clone()
}

async fn portions(cafe: &Cafe, staff: &Person, dish: Uuid, left: Value) {
    let path = format!("/api/menu/items/{dish}/portions");
    ok(&cafe.call(staff, "PUT", &path, Some(json!({ "left": left }))).await);
}

fn first_reason(reply: &Reply) -> &str {
    reply.body["lines"][0]["reason"].as_str().unwrap_or_default()
}

#[tokio::test]
async fn an_option_costs_the_same_in_the_basket_the_order_and_the_total() {
    let cafe = cafe().await;
    let (owner, guest) = (cafe.staff().await, cafe.guest().await);
    let eggs = options(&cafe, &owner, 1, &[("Soft", 0), ("Fried", 200)]).await;

    let plain = cafe.put(&guest, Uuid::now_v7(), cafe.nasi, 1).await;
    assert_eq!(plain.status, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(first_reason(&plain), "choose_again");
    let both = json!({ "optionIds": eggs });
    assert_eq!(first_reason(&cafe.put_wanted(&guest, cafe.nasi, both).await.1), "choose_again");

    let fried = json!({ "optionIds": [eggs[1]] });
    let (line, reply) = cafe.put_wanted(&guest, cafe.nasi, fried).await;
    ok(&reply);
    assert_eq!(reply.body["lines"][0]["unitPriceSen"], 2090);
    assert_eq!(reply.body["lines"][0]["choices"][0]["name"], "Fried");
    assert_eq!(reply.body["totals"]["totalSen"], 2090);
    let order = cafe.send(&guest, "with-an-egg", &[line]).await;
    ok(&order);
    assert_eq!(order.body["lines"][0]["choices"][0]["priceSen"], 200);
    assert_eq!(order.body["totals"]["totalSen"], 2090);

    // A dearer egg changes nothing about an order that was sent.
    let menu = cafe.get(&owner, "/api/menu").await;
    let mut group = menu["optionGroups"][0].clone();
    group["choices"][1]["priceSen"] = json!(900);
    let path = format!("/api/menu/options/{}", group["id"].as_str().unwrap());
    ok(&cafe.call(&owner, "PUT", &path, Some(group.clone())).await);
    assert_eq!(cafe.call(&owner, "PUT", &path, Some(group)).await.status, StatusCode::CONFLICT);
    let mine = cafe.get(&guest, "/api/guest/rounds").await;
    assert_eq!(mine[0]["totals"]["totalSen"], 2090);
}

#[tokio::test]
async fn a_size_that_sells_out_is_named_in_the_basket() {
    let cafe = cafe().await;
    let (owner, guest) = (cafe.staff().await, cafe.guest().await);
    let mut sizes = [choice("Small", 1500), choice("Large", 2200)];
    ok(&cafe.change_dish(&owner, cafe.nasi, &[("sizes", json!(sizes))]).await);
    assert_eq!(cafe.dish(cafe.nasi).await["priceSen"], 1500, "from the lowest");
    let small = json!({ "sizeId": sizes[0]["id"] });
    let (line, reply) = cafe.put_wanted(&guest, cafe.nasi, small).await;
    ok(&reply);

    sizes[0]["isAvailable"] = json!(false);
    ok(&cafe.change_dish(&owner, cafe.nasi, &[("sizes", json!(sizes))]).await);
    assert_eq!(cafe.dish(cafe.nasi).await["priceSen"], 2200);
    let basket = cafe.get(&guest, "/api/guest/basket").await;
    assert_eq!(basket["lines"][0]["problem"], "sold_out");
    assert_eq!(basket["totals"]["totalSen"], 0);
    let sent = cafe.send(&guest, "small-is-gone", &[line]).await;
    assert_eq!(sent.body["code"], "lines_unavailable");
    let left = cafe.call(&guest, "DELETE", "/api/guest/basket/sold-out", None).await;
    assert_eq!(left.body["lines"], json!([]));
}

#[tokio::test]
async fn a_round_with_bar_and_kitchen_items_splits_into_two_tickets() {
    let cafe = cafe().await;
    let owner = cafe.staff().await;
    let (cook, _) = cafe.person("Raj", Role::Kitchen).await;
    screen_on(&cafe, &owner).await;
    bar(&cafe, &owner).await;
    let round = cafe.order(&cafe.guest().await).await;
    assert!(tickets(&cafe, &cook).await.is_empty(), "nobody has accepted it");

    assert_eq!(accept(&cafe, &owner, &round).await["status"], "confirmed");
    let two = tickets(&cafe, &cook).await;
    assert_eq!(two.len(), 2);
    let names: Vec<&Value> = two.iter().map(|ticket| &ticket["lines"][0]["name"]).collect();
    assert_eq!(names, ["Nasi Lemak", "Sarawak Laksa"]);
    assert_eq!(two[0]["stationId"], Value::Null);
    assert_ne!(two[1]["stationId"], Value::Null);
    assert!(two[0].to_string().find("Sen").is_none(), "the kitchen sees no price");

    ok(&tap(&cafe, &cook, &two[0], "start").await);
    assert_eq!(status(&cafe, &owner, &round).await, "preparing");
    // Both stations finish at the same moment.
    let (a, b) = (tap(&cafe, &cook, &two[0], "ready"), tap(&cafe, &cook, &two[1], "ready"));
    let (a, b) = futures::join!(a, b);
    ok(&a);
    ok(&b);
    assert_eq!(status(&cafe, &owner, &round).await, "ready");
    assert!(tickets(&cafe, &cook).await.is_empty());
    ok(&tap(&cafe, &cook, &two[0], "ready").await);

    let (waiter, _) = cafe.person("Ben", Role::Waiter).await;
    assert_eq!(cafe.call(&waiter, "GET", TICKETS, None).await.status, StatusCode::FORBIDDEN);
}

#[tokio::test]
async fn the_kitchen_sees_a_void_crossed_out_with_its_reason() {
    let cafe = cafe().await;
    let owner = cafe.staff().await;
    screen_on(&cafe, &owner).await;
    let round = accept(&cafe, &owner, &cafe.order(&cafe.guest().await).await).await;

    // First one dish comes off, then the whole order.
    let path = format!("/api/rounds/{}", round["id"].as_str().unwrap());
    let nasi = &round["lines"][0];
    let edit = json!({ "version": round["version"], "counterNote": "Out of prawns",
        "lines": [{ "id": nasi["id"], "dishId": nasi["dishId"], "quantity": 1 }] });
    let edited = cafe.call(&owner, "PATCH", &path, Some(edit)).await;
    ok(&edited);
    let ticket = tickets(&cafe, &owner).await.remove(0);
    let struck: Vec<&Value> =
        ticket["lines"].as_array().unwrap().iter().map(|line| &line["isStruck"]).collect();
    assert_eq!(struck, [false, true]);
    assert_eq!(ticket["counterNote"], "Out of prawns");

    let body = json!({ "version": edited.body["version"], "reason": "Guest left" });
    ok(&post(&cafe, &owner, &format!("{path}/cancel"), body).await);
    let ticket = tickets(&cafe, &owner).await.remove(0);
    assert_eq!(
        (&ticket["status"], &ticket["voidReason"]),
        (&json!("cancelled"), &json!("Guest left"))
    );
    assert_eq!(tap(&cafe, &owner, &ticket, "start").await.body["code"], "invalid_transition");
    ok(&tap(&cafe, &owner, &ticket, "dismiss").await);
    assert!(tickets(&cafe, &owner).await.is_empty());
}

#[tokio::test]
async fn without_a_kitchen_screen_the_counter_does_it_all() {
    let cafe = cafe().await;
    let owner = cafe.staff().await;
    let round = accept(&cafe, &owner, &cafe.order(&cafe.guest().await).await).await;
    assert_eq!(round["status"], "preparing");
    assert_eq!(tickets(&cafe, &owner).await[0]["status"], "cooking");
    let path = format!("/api/rounds/{}/ready", round["id"].as_str().unwrap());
    ok(&post(&cafe, &owner, &path, json!({ "version": round["version"] })).await);
    assert!(tickets(&cafe, &owner).await.is_empty());
}

#[tokio::test]
async fn rush_comes_first() {
    let cafe = cafe().await;
    let owner = cafe.staff().await;
    let (cook, _) = cafe.person("Raj", Role::Kitchen).await;
    let guest = cafe.guest().await;
    let first = accept(&cafe, &owner, &cafe.order(&guest).await).await;
    let second = accept(&cafe, &owner, &cafe.order(&guest).await).await;
    let path = format!("/api/rounds/{}/rush", second["id"].as_str().unwrap());
    let reply = post(&cafe, &cook, &path, json!({ "isRush": true })).await;
    ok(&reply);
    assert_eq!(reply.body["isRush"], true);
    let order: Vec<Value> =
        tickets(&cafe, &cook).await.iter().map(|ticket| ticket["roundId"].clone()).collect();
    assert_eq!(order, [second["id"].clone(), first["id"].clone()]);
}

#[tokio::test]
async fn twenty_orders_for_the_last_five_portions_sell_exactly_five() {
    let cafe = cafe().await;
    let owner = cafe.staff().await;
    portions(&cafe, &owner, cafe.nasi, json!(5)).await;
    let mut phones = vec![];
    for table in 0..20 {
        let guest = cafe.guest_at(&(table % 12 + 1).to_string()).await;
        let line = cafe.fill(&guest, &[(cafe.nasi, 1)]).await;
        phones.push((guest, line, format!("last-portion-{table}")));
    }
    let sends = phones.iter().map(|(guest, line, key)| cafe.send(guest, key, line));
    let replies = futures::future::join_all(sends).await;
    let sold = replies.iter().filter(|reply| reply.status == StatusCode::CREATED).count();
    for refused in replies.iter().filter(|reply| reply.status != StatusCode::CREATED) {
        assert_eq!(refused.body["code"], "lines_unavailable", "{}", refused.body);
        assert_eq!(first_reason(refused), "not_enough");
    }
    assert_eq!(sold, 5);
    let dish = cafe.dish(cafe.nasi).await;
    assert_eq!((&dish["portionsLeft"], &dish["isAvailable"]), (&json!(0), &json!(false)));

    // "Mark in stock" ends a count that reached zero.
    let path = format!("/api/menu/items/{}/availability", cafe.nasi);
    ok(&post(&cafe, &owner, &path, json!({ "isAvailable": true })).await);
    let dish = cafe.dish(cafe.nasi).await;
    assert_eq!((&dish["portionsLeft"], &dish["isAvailable"]), (&Value::Null, &json!(true)));
}

#[tokio::test]
async fn portions_come_back_until_the_cooking_starts() {
    let cafe = cafe().await;
    let (owner, guest) = (cafe.staff().await, cafe.guest().await);
    let left = async || cafe.dish(cafe.nasi).await["portionsLeft"].clone();
    portions(&cafe, &owner, cafe.nasi, json!(4)).await;
    let cancel = async |round: &Value| {
        let path = format!("/api/rounds/{}/cancel", round["id"].as_str().unwrap());
        let body = json!({ "version": round["version"], "reason": "Guest left" });
        ok(&post(&cafe, &owner, &path, body).await);
    };
    let new = cafe.order(&guest).await;
    assert_eq!(left().await, 3);
    cancel(&new).await;
    assert_eq!(left().await, 4);
    let cooking = accept(&cafe, &owner, &cafe.order(&guest).await).await;
    cancel(&cooking).await;
    assert_eq!(left().await, 3);

    // A friend's three leave nothing for these two.
    let line = cafe.fill(&guest, &[(cafe.nasi, 3), (cafe.nasi, 2)]).await;
    let basket = cafe.get(&guest, "/api/guest/basket").await;
    assert_eq!(basket["lines"][0]["problem"], Value::Null);
    assert_eq!(basket["lines"][1]["problem"], "not_enough");
    let sent = cafe.send(&guest, "too-many", &line).await;
    assert_eq!(first_reason(&sent), "not_enough");
    assert_eq!(left().await, 3, "nothing was taken");
}

#[tokio::test]
async fn a_combo_sends_each_part_to_its_station() {
    let cafe = cafe().await;
    let (owner, guest) = (cafe.staff().await, cafe.guest().await);
    bar(&cafe, &owner).await;
    let mut set = cafe.edited(cafe.nasi, "name", json!("Lunch Set")).await;
    let slot = |name: &str, dishes: &[Uuid]| json!({ "name": name, "dishIds": dishes });
    set["priceSen"] = json!(3000);
    set["combo"] = json!([slot("Main", &[cafe.nasi]), slot("Second", &[cafe.laksa, cafe.nasi])]);
    let added = post(&cafe, &owner, "/api/menu/items", set.clone()).await;
    ok(&added);
    let id: Uuid = serde_json::from_value(added.body["id"].clone()).unwrap();
    let wanted = json!({ "partIds": [cafe.nasi, cafe.laksa] });
    let (line, reply) = cafe.put_wanted(&guest, id, wanted).await;
    ok(&reply);
    assert_eq!(reply.body["totals"]["totalSen"], 3000, "one price");
    let sent = cafe.send(&guest, "one-lunch-set", &[line]).await;
    ok(&sent);
    accept(&cafe, &owner, &sent.body).await;
    let two = tickets(&cafe, &owner).await;
    assert_eq!(two.len(), 2);
    assert_eq!(two[1]["lines"][0]["details"], json!(["Lunch Set"]));

    // A dish in a combo can't start asking for a size.
    let sizes = json!([choice("Small", 1500)]);
    let refused = cafe.change_dish(&owner, cafe.laksa, &[("sizes", sizes)]).await;
    assert_eq!(refused.body["field"], "combo");
    set["combo"] = json!([slot("Itself", &[id])]);
    assert_eq!(post(&cafe, &owner, "/api/menu/items", set).await.body["field"], "combo");
}

#[tokio::test]
async fn paused_stops_phones_but_not_staff_and_busy_adds_minutes() {
    let cafe = cafe().await;
    let (owner, guest) = (cafe.staff().await, cafe.guest().await);
    let set = async |body: Value| cafe.call(&owner, "PUT", "/api/service", Some(body)).await;
    let line = cafe.fill(&guest, &[(cafe.nasi, 1)]).await;
    let wait = async || cafe.get(&guest, "/api/guest/basket").await["wait"].clone();
    assert_eq!(wait().await, json!({ "from": 10, "to": 15 }));

    ok(&set(json!({ "mode": "busy", "extraMinutes": 20, "forMinutes": 60 })).await);
    assert_eq!(wait().await, json!({ "from": 30, "to": 35 }));
    assert_eq!(cafe.get(&guest, "/api/outlet").await["service"]["mode"], "busy");

    ok(&set(json!({ "mode": "paused", "forMinutes": 30 })).await);
    let refused = cafe.send(&guest, "while-paused", &line).await;
    assert_eq!(refused.body["code"], "ordering_paused");
    let floor = cafe.get(&owner, "/api/tables").await;
    let party = floor["parties"][0]["id"].as_str().unwrap().to_owned();
    let request = axum::http::Request::builder()
        .method("POST")
        .uri(format!("/api/sessions/{party}/rounds"))
        .header("idempotency-key", "staff-may-always");
    let body = json!({ "lines": [{ "dishId": cafe.nasi, "quantity": 1 }] });
    let by_staff = support::finish(cafe.raw(&owner, request, Some(body)).await).await;
    assert_eq!(by_staff.status, StatusCode::CREATED, "{}", by_staff.body);

    ok(&set(json!({ "mode": "normal" })).await);
    ok(&cafe.send(&guest, "while-paused", &line).await);
    assert_eq!(set(json!({ "mode": "busy" })).await.body["field"], "minutes");
}

#[tokio::test]
async fn ordering_again_fills_the_basket_and_says_what_changed() {
    let cafe = cafe().await;
    let (owner, guest) = (cafe.staff().await, cafe.guest().await);
    let round = cafe.order(&guest).await;
    ok(&cafe.change_dish(&owner, cafe.nasi, &[("priceSen", json!(1990))]).await);
    let path = format!("/api/menu/items/{}/availability", cafe.laksa);
    ok(&post(&cafe, &owner, &path, json!({ "isAvailable": false })).await);

    let copy = format!("/api/guest/rounds/{}/copy", round["id"].as_str().unwrap());
    let again = cafe.call(&guest, "POST", &copy, None).await;
    ok(&again);
    assert_eq!(again.body["added"], 1);
    assert_eq!(again.body["leftOut"][0]["reason"], "sold_out");
    let change = json!([{ "name": "Nasi Lemak", "oldSen": 1890, "newSen": 1990 }]);
    assert_eq!(again.body["newPrices"], change);
    let basket = cafe.get(&guest, "/api/guest/basket").await;
    assert_eq!(basket["lines"][0]["unitPriceSen"], 1990);
    assert_eq!(cafe.get(&guest, "/api/guest/rounds").await.as_array().unwrap().len(), 1);

    let stranger = cafe.guest_at("9").await;
    assert_eq!(cafe.call(&stranger, "POST", &copy, None).await.status, StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn the_counter_changes_a_choice_at_todays_price() {
    let cafe = cafe().await;
    let (owner, guest) = (cafe.staff().await, cafe.guest().await);
    let eggs = options(&cafe, &owner, 1, &[("Soft", 0), ("Fried", 200)]).await;
    let soft = json!({ "optionIds": [eggs[0]] });
    let (line, _) = cafe.put_wanted(&guest, cafe.nasi, soft.clone()).await;
    let round = cafe.send(&guest, "soft-egg-please", &[line]).await.body;
    let path = format!("/api/rounds/{}", round["id"].as_str().unwrap());
    let old = &round["lines"][0];
    let edit = |wanted: Value, version: &Value| {
        json!({ "version": version, "lines": [{ "id": old["id"], "dishId": cafe.nasi,
            "quantity": 1, "wanted": wanted }] })
    };
    let same = cafe.call(&owner, "PATCH", &path, Some(edit(soft, &round["version"]))).await;
    ok(&same);
    assert_eq!(same.body["lastEdit"]["summary"], "Counter reviewed order");
    let version = &same.body["version"];
    let fried = json!({ "optionIds": [eggs[1]] });
    let changed = cafe.call(&owner, "PATCH", &path, Some(edit(fried, version))).await;
    ok(&changed);
    assert_eq!(changed.body["lines"][0]["unitPriceSen"], 2090);
    assert_eq!(changed.body["lines"][0]["swappedFrom"], Value::Null);
    let none = edit(json!({}), &changed.body["version"]);
    let refused = cafe.call(&owner, "PATCH", &path, Some(none)).await;
    assert_eq!(refused.body["field"], "choices");
}

#[tokio::test]
async fn a_split_bill_keeps_both_halves_in_the_kitchen() {
    let cafe = cafe().await;
    let owner = cafe.staff().await;
    screen_on(&cafe, &owner).await;
    let round = accept(&cafe, &owner, &cafe.order(&cafe.guest().await).await).await;
    let path = format!("/api/sessions/{}/split", round["sessionId"].as_str().unwrap());
    let to = json!({ "tableId": cafe.table("9").await.id.0 });
    let pick = json!([{ "lineId": round["lines"][0]["id"], "quantity": 1 }]);
    ok(&post(&cafe, &owner, &path, json!({ "lines": pick, "to": to })).await);
    let two = tickets(&cafe, &owner).await;
    let mut shown: Vec<(String, String)> = two
        .iter()
        .map(|t| (t["tableLabel"].to_string(), t["lines"][0]["name"].to_string()))
        .collect();
    shown.sort_unstable();
    let quoted = |a: &str, b: &str| (format!("\"{a}\""), format!("\"{b}\""));
    assert_eq!(shown, [quoted("4", "Sarawak Laksa"), quoted("9", "Nasi Lemak")]);
}
