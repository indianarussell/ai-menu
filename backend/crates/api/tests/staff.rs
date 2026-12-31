//! Devices, PINs, roles, approvals and the audit log, over HTTP.

mod support;

use axum::http::{Request, StatusCode};
use domain::Role;
use serde_json::{Value, json};
use support::{Cafe, PIN, Person, cafe, cookie_from, finish};
use uuid::Uuid;

async fn step(cafe: &Cafe, who: &Person, round: &Value, action: &str) -> support::Reply {
    let path = format!("/api/rounds/{}/{action}", round["id"].as_str().unwrap());
    let body = json!({ "version": round["version"], "reason": "Test" });
    cafe.call(who, "POST", &path, Some(body)).await
}

/// An order the counter has accepted, so the kitchen is cooking it.
async fn accepted(cafe: &Cafe, owner: &Person) -> Value {
    let round = cafe.order(&cafe.guest().await).await;
    let reply = step(cafe, owner, &round, "accept").await;
    assert_eq!(reply.body["status"], "preparing");
    reply.body
}

async fn log(cafe: &Cafe, owner: &Person) -> Vec<Value> {
    let page = cafe.call(owner, "GET", "/api/admin/audit", None).await.body;
    page["entries"].as_array().unwrap().clone()
}

async fn approval(
    cafe: &Cafe,
    who: &Person,
    manager: Uuid,
    round: &Value,
    sen: i64,
) -> support::Reply {
    let body = json!({ "action": "void_round", "targetId": round["id"], "amountSen": sen,
                       "staffId": manager, "pin": PIN });
    cafe.call(who, "POST", "/api/staff/approvals", Some(body)).await
}

#[tokio::test]
async fn the_first_device_creates_the_owner_and_the_code_works_once() {
    let cafe = cafe().await;
    let nobody = Person::default();
    let door = cafe.call(&nobody, "GET", "/api/staff/door", None).await.body;
    assert_eq!((&door["deviceName"], &door["needsOwner"]), (&Value::Null, &json!(true)));

    let code = cafe.code().await;
    let without = json!({ "code": code, "deviceName": "Counter" });
    let reply = cafe.call(&nobody, "POST", "/api/staff/devices", Some(without)).await;
    assert_eq!(reply.body["code"], "rule_violation", "somebody has to be in charge");

    // The refused try didn't use the code up. Small letters are fine too.
    let body = json!({ "code": code.to_lowercase(), "deviceName": "Counter",
                       "owner": { "name": "Aina", "pin": PIN } });
    let reply = cafe.call(&nobody, "POST", "/api/staff/devices", Some(body.clone())).await;
    assert_eq!(reply.status, StatusCode::NO_CONTENT, "{}", reply.body);
    let counter = Person { cookie: Some(cookie_from(&reply)) };
    let door = cafe.call(&counter, "GET", "/api/staff/door", None).await.body;
    assert_eq!(
        (&door["signedIn"]["name"], &door["signedIn"]["role"]),
        (&json!("Aina"), &json!("owner"))
    );

    let again = cafe.call(&nobody, "POST", "/api/staff/devices", Some(body)).await;
    assert_eq!(
        (again.status, &again.body["code"]),
        (StatusCode::UNAUTHORIZED, &json!("wrong_code"))
    );
}

#[tokio::test]
async fn a_code_can_not_make_a_second_owner() {
    let cafe = cafe().await;
    let owner = cafe.staff().await;
    let made = cafe.call(&owner, "POST", "/api/admin/devices/code", None).await.body;
    let body = json!({ "code": made["code"], "deviceName": "Waiter phone",
                       "owner": { "name": "Mallory", "pin": PIN } });
    let reply = cafe.call(&Person::default(), "POST", "/api/staff/devices", Some(body)).await;
    let phone = Person { cookie: Some(cookie_from(&reply)) };
    let door = cafe.call(&phone, "GET", "/api/staff/door", None).await.body;
    assert_eq!(door["signedIn"], Value::Null);
    assert_eq!(door["people"].as_array().unwrap().len(), 1, "no Mallory");
}

#[tokio::test]
async fn a_strange_device_learns_nothing() {
    let cafe = cafe().await;
    cafe.staff().await;
    let door = cafe.call(&Person::default(), "GET", "/api/staff/door", None).await.body;
    assert_eq!((&door["people"], &door["deviceName"]), (&json!([]), &Value::Null));
    let who = cafe.hire("Ben", Role::Cashier, false).await;
    let reply = cafe.sign_in(&Person::default(), who, PIN).await;
    assert_eq!(reply.body["code"], "not_signed_in", "a right PIN is not enough");
}

#[tokio::test]
async fn switching_person_changes_what_the_device_may_do() {
    let cafe = cafe().await;
    let tablet = cafe.staff().await;
    let ben = cafe.hire("Ben", Role::Cashier, false).await;
    let see = async || cafe.call(&tablet, "GET", "/api/admin/settings", None).await.status;
    assert_eq!(see().await, StatusCode::OK);
    assert_eq!(cafe.sign_in(&tablet, ben, PIN).await.status, StatusCode::NO_CONTENT);
    let door = cafe.call(&tablet, "GET", "/api/staff/door", None).await.body;
    assert_eq!(door["signedIn"]["name"], "Ben");
    assert_eq!(see().await, StatusCode::FORBIDDEN);
    cafe.call(&tablet, "POST", "/api/staff/sign-out", None).await;
    assert_eq!(see().await, StatusCode::UNAUTHORIZED);
}

#[tokio::test]
async fn five_wrong_pins_lock_one_person_on_one_device() {
    let cafe = cafe().await;
    let owner = cafe.staff().await;
    let ben = cafe.hire("Ben", Role::Cashier, false).await;
    let mei = cafe.hire("Mei", Role::Waiter, false).await;
    let tablet = cafe.new_device().await;
    for left in [4, 3, 2, 1] {
        let reply = cafe.sign_in(&tablet, ben, "908172").await;
        assert_eq!(
            (&reply.body["code"], &reply.body["triesLeft"]),
            (&json!("wrong_pin"), &json!(left))
        );
    }
    assert_eq!(cafe.sign_in(&tablet, ben, "908172").await.body["code"], "pin_locked");
    assert_eq!(
        cafe.sign_in(&tablet, ben, PIN).await.body["code"],
        "pin_locked",
        "even the right one"
    );
    // Nobody else is held up, and Ben can use another device.
    assert_eq!(cafe.sign_in(&tablet, mei, PIN).await.status, StatusCode::NO_CONTENT);
    let other = cafe.new_device().await;
    assert_eq!(cafe.sign_in(&other, ben, PIN).await.status, StatusCode::NO_CONTENT);

    let entries = log(&cafe, &owner).await;
    let count = |action: &str| entries.iter().filter(|e| e["action"] == action).count();
    assert_eq!((count("pin.failed"), count("pin.locked")), (4, 1));
    assert!(!json!(entries).to_string().contains("908172"), "PINs never reach the log");
}

#[tokio::test]
async fn many_guesses_at_once_get_no_more_than_five_tries() {
    let cafe = cafe().await;
    cafe.staff().await;
    let ben = cafe.hire("Ben", Role::Cashier, false).await;
    let tablet = cafe.new_device().await;
    let guesses = (0..30).map(|_| cafe.sign_in(&tablet, ben, "908172"));
    let replies = futures::future::join_all(guesses).await;
    let checked = replies.iter().filter(|r| r.body["code"] == "wrong_pin").count();
    assert!(checked <= 4, "{checked} PINs were checked before the lock");
}

/// Section 3 of the requirements, checked on the real routes.
#[tokio::test]
async fn each_role_may_do_what_the_table_says_and_no_more() {
    let cafe = cafe().await;
    let owner = cafe.staff().await;
    let settings = cafe.call(&owner, "GET", "/api/admin/settings", None).await.body;
    let sold = format!("/api/menu/items/{}/availability", cafe.nasi);
    let dish = format!("/api/menu/items/{}", cafe.nasi);

    for (role, name) in [(Role::Cashier, "Ben"), (Role::Waiter, "Mei"), (Role::Kitchen, "Raj")] {
        let (person, _) = cafe.person(name, role).await;
        let is = |allowed: &[Role]| allowed.contains(&role);
        let check = |what: &str, reply: &support::Reply, allowed: bool| {
            let refused = reply.status == StatusCode::FORBIDDEN;
            assert_eq!(!refused, allowed, "{name} ({}), {what}: {}", role.as_str(), reply.body);
            if refused {
                assert_eq!(reply.body["code"], "not_allowed", "{name}, {what}");
            }
        };
        use Role::{Cashier, Kitchen, Waiter};

        let round = cafe.order(&cafe.guest().await).await;
        check("accept", &step(&cafe, &person, &round, "accept").await, is(&[Cashier, Waiter]));
        let round = accepted(&cafe, &owner).await;
        let ready = step(&cafe, &person, &round, "ready").await;
        check("ready", &ready, is(&[Cashier, Kitchen]));
        let round = accepted(&cafe, &owner).await;
        let round = step(&cafe, &owner, &round, "ready").await.body;
        check("serve", &step(&cafe, &person, &round, "serve").await, is(&[Cashier, Waiter]));
        let round = cafe.order(&cafe.guest().await).await;
        check(
            "cancel a new one",
            &step(&cafe, &person, &round, "cancel").await,
            is(&[Cashier, Waiter]),
        );

        let round = cafe.order(&cafe.guest().await).await;
        let path = format!("/api/rounds/{}", round["id"].as_str().unwrap());
        let line = &round["lines"][0];
        let edit = json!({ "version": 1, "lines": [{ "id": line["id"], "dishId": line["dishId"], "quantity": 1 }] });
        check(
            "edit",
            &cafe.call(&person, "PATCH", &path, Some(edit)).await,
            is(&[Cashier, Waiter]),
        );

        let party = round["sessionId"].as_str().unwrap();
        let table = cafe.table("9").await;
        let zone = table.zone.0;
        let lines = json!([{ "dishId": cafe.nasi, "quantity": 1 }]);
        let state = format!("/api/tables/{}/state", table.id.0);
        let rounds = format!("/api/sessions/{party}/rounds");
        for (method, path, body) in [
            ("PUT", state, json!({ "state": "vacant" })),
            ("POST", "/api/sessions".into(), json!({ "tableId": null })),
            ("POST", format!("/api/sessions/{party}/move"), json!({ "tableId": Uuid::nil() })),
            ("POST", format!("/api/sessions/{party}/merge"), json!({ "fromId": party })),
            ("POST", format!("/api/sessions/{party}/split"), json!({ "lines": [], "to": {} })),
            ("POST", format!("/api/sessions/{party}/close"), json!({})),
            ("POST", format!("/api/service-requests/{party}/acknowledge"), json!({})),
            ("POST", rounds, json!({ "lines": lines })),
        ] {
            let request = Request::builder()
                .method(method)
                .uri(&path)
                .header("idempotency-key", Uuid::now_v7().to_string());
            let reply = support::finish(cafe.raw(&person, request, Some(body)).await).await;
            check(&format!("{method} {path}"), &reply, is(&[Cashier, Waiter]));
        }
        let floor = cafe.get(&person, "/api/tables").await;
        assert_eq!(floor["tables"][0]["qrKey"].is_string(), is(&[Cashier, Waiter]));
        let nine = format!("/api/admin/tables/{}", table.id.0);
        let nine_key = format!("{nine}/key");

        let off = Some(json!({ "isAvailable": true }));
        check("sold out", &cafe.call(&person, "POST", &sold, off).await, is(&[Cashier, Kitchen]));
        let draft = cafe.edited(cafe.nasi, "priceSen", json!(1)).await;
        for (method, path, body) in [
            ("PUT", dish.as_str(), Some(draft.clone())),
            ("DELETE", dish.as_str(), None),
            ("POST", "/api/menu/items", Some(draft)),
            ("POST", "/api/menu/categories", Some(json!({ "name": "X" }))),
            ("POST", "/api/menu/photos", Some(json!({ "format": "webp" }))),
            ("GET", "/api/admin/settings", None),
            ("PUT", "/api/admin/settings", Some(settings.clone())),
            ("GET", "/api/admin/staff", None),
            ("POST", "/api/admin/staff", Some(json!({ "name": "X", "role": "owner", "pin": PIN }))),
            ("GET", "/api/admin/devices", None),
            ("POST", "/api/admin/devices/code", None),
            ("GET", "/api/admin/audit", None),
            ("POST", "/api/admin/zones", Some(json!({ "name": "VIP" }))),
            ("POST", "/api/admin/tables", Some(json!({ "zoneId": zone, "labels": ["90"] }))),
            ("PUT", nine.as_str(), Some(json!({ "zoneId": zone, "label": "99", "version": 1 }))),
            ("DELETE", nine.as_str(), None),
            ("POST", nine_key.as_str(), None),
        ] {
            check(
                &format!("{method} {path}"),
                &cafe.call(&person, method, path, body).await,
                false,
            );
        }
    }
    assert_eq!(cafe.dish(cafe.nasi).await["priceSen"], 1890);
}

#[tokio::test]
async fn a_void_needs_a_managers_pin() {
    let cafe = cafe().await;
    let (owner, aina) = cafe.person("Aina", Role::Owner).await;
    let (ben, ben_id) = cafe.person("Ben", Role::Cashier).await;
    let round = accepted(&cafe, &owner).await;
    let total = 1890 + 1650;

    let reply = step(&cafe, &ben, &round, "cancel").await;
    assert_eq!(
        (reply.status, &reply.body["code"]),
        (StatusCode::FORBIDDEN, &json!("approval_needed"))
    );
    assert_eq!(reply.body["amountSen"], total);

    let by_himself = approval(&cafe, &ben, ben_id, &round, total).await;
    assert_eq!(by_himself.body["code"], "not_allowed", "Ben is no manager");

    let cancel = async |round: &Value, grant: &Value| {
        let path = format!("/api/rounds/{}/cancel", round["id"].as_str().unwrap());
        let body = json!({ "version": round["version"], "reason": "Burnt", "approvalId": grant });
        cafe.call(&ben, "POST", &path, Some(body)).await
    };
    // Given for less, or for another order, it is worth nothing.
    let less = approval(&cafe, &ben, aina, &round, total - 1).await.body["id"].clone();
    assert_eq!(cancel(&round, &less).await.body["code"], "approval_needed");
    let other = accepted(&cafe, &owner).await;
    let grant = approval(&cafe, &ben, aina, &round, total).await.body["id"].clone();
    assert_eq!(cancel(&other, &grant).await.body["code"], "approval_needed");
    // Nor in somebody else's hands.
    let (mei, _) = cafe.person("Mei", Role::Waiter).await;
    let path = format!("/api/rounds/{}/cancel", round["id"].as_str().unwrap());
    let body = json!({ "version": round["version"], "reason": "x", "approvalId": grant });
    assert_eq!(cafe.call(&mei, "POST", &path, Some(body)).await.body["code"], "approval_needed");

    let done = cancel(&round, &grant).await;
    assert_eq!(done.body["status"], "cancelled", "{}", done.body);
    assert_eq!(cancel(&other, &grant).await.body["code"], "approval_needed", "works once");

    let entries = log(&cafe, &owner).await;
    let entry = entries.iter().find(|e| e["action"] == "round.voided").unwrap();
    assert_eq!((&entry["staffId"], &entry["approverId"]), (&json!(ben_id), &json!(aina)));
    assert_eq!(
        (&entry["after"]["reason"], &entry["after"]["voided_sen"]),
        (&json!("Burnt"), &json!("3540"))
    );
}

#[tokio::test]
async fn taking_food_off_an_accepted_order_needs_nobody_but_is_logged() {
    let cafe = cafe().await;
    let owner = cafe.staff().await;
    let (ben, ben_id) = cafe.person("Ben", Role::Cashier).await;
    let round = accepted(&cafe, &owner).await;
    let path = format!("/api/rounds/{}", round["id"].as_str().unwrap());
    let nasi = &round["lines"][0];
    let line = json!({ "id": nasi["id"], "dishId": nasi["dishId"], "quantity": 1 });
    let body = json!({ "version": round["version"], "lines": [line] });
    let reply = cafe.call(&ben, "PATCH", &path, Some(body)).await;
    assert_eq!(reply.status, StatusCode::OK, "{}", reply.body);
    let entry = &log(&cafe, &owner).await[0];
    assert_eq!((&entry["action"], &entry["staffId"]), (&json!("round.edited"), &json!(ben_id)));
    assert_eq!(
        (&entry["before"]["net_sen"], &entry["after"]["net_sen"]),
        (&json!("3540"), &json!("1890"))
    );
    assert_eq!(entry["after"]["changes"], "Removed Sarawak Laksa");
}

#[tokio::test]
async fn an_approver_needs_no_second_person() {
    let cafe = cafe().await;
    let owner = cafe.staff().await;
    let id = cafe.hire("Siti", Role::Waiter, true).await;
    let phone = cafe.new_device().await;
    cafe.sign_in(&phone, id, PIN).await;
    let round = accepted(&cafe, &owner).await;
    assert_eq!(step(&cafe, &phone, &round, "cancel").await.body["status"], "cancelled");
}

#[tokio::test]
async fn a_cancelled_device_is_refused_at_once() {
    let cafe = cafe().await;
    let owner = cafe.staff().await;
    let (ben, _) = cafe.person("Ben", Role::Cashier).await;
    let devices = cafe.call(&owner, "GET", "/api/admin/devices", None).await.body;
    let lost = devices.as_array().unwrap().iter().find(|d| d["isThisOne"] == false).unwrap();
    let path = format!("/api/admin/devices/{}", lost["id"].as_str().unwrap());
    assert_eq!(cafe.call(&ben, "GET", "/api/rounds", None).await.status, StatusCode::OK);
    assert_eq!(cafe.call(&owner, "DELETE", &path, None).await.status, StatusCode::NO_CONTENT);
    assert_eq!(cafe.call(&ben, "GET", "/api/rounds", None).await.status, StatusCode::UNAUTHORIZED);
    let door = cafe.call(&ben, "GET", "/api/staff/door", None).await.body;
    assert_eq!((&door["deviceName"], &door["people"]), (&Value::Null, &json!([])));
}

#[tokio::test]
async fn someone_who_leaves_is_signed_out_and_stays_in_the_log() {
    let cafe = cafe().await;
    let (owner, aina) = cafe.person("Aina", Role::Owner).await;
    let (ben, id) = cafe.person("Ben", Role::Cashier).await;
    let path = format!("/api/admin/staff/{id}");
    assert_eq!(cafe.call(&owner, "DELETE", &path, None).await.status, StatusCode::NO_CONTENT);
    assert_eq!(cafe.call(&ben, "GET", "/api/rounds", None).await.status, StatusCode::UNAUTHORIZED);
    assert_eq!(cafe.sign_in(&ben, id, PIN).await.status, StatusCode::NOT_FOUND);
    let people = cafe.call(&owner, "GET", "/api/admin/staff", None).await.body;
    let row = people.as_array().unwrap().iter().find(|p| p["id"] == json!(id)).unwrap();
    assert_eq!((&row["name"], &row["isArchived"]), (&json!("Ben"), &json!(true)));

    let alone = cafe.call(&owner, "DELETE", &format!("/api/admin/staff/{aina}"), None).await;
    assert_eq!(alone.body["field"], "last_owner");
    let demote = json!({ "name": "Aina", "role": "waiter", "isApprover": false, "version": 1 });
    let demoted = cafe.call(&owner, "PUT", &format!("/api/admin/staff/{aina}"), Some(demote)).await;
    assert_eq!(demoted.body["field"], "last_owner");
}

#[tokio::test]
async fn a_new_pin_works_and_the_old_one_does_not() {
    let cafe = cafe().await;
    let owner = cafe.staff().await;
    let (ben, id) = cafe.person("Ben", Role::Cashier).await;
    let easy = json!({ "oldPin": PIN, "newPin": "123456" });
    let reply = cafe.call(&ben, "PUT", "/api/staff/pin", Some(easy)).await;
    assert_eq!(reply.body["field"], "pin_too_easy");
    let own = json!({ "oldPin": PIN, "newPin": "770155" });
    assert_eq!(
        cafe.call(&ben, "PUT", "/api/staff/pin", Some(own)).await.status,
        StatusCode::NO_CONTENT
    );
    assert_eq!(
        cafe.call(&ben, "GET", "/api/rounds", None).await.status,
        StatusCode::OK,
        "still in"
    );
    assert_eq!(cafe.sign_in(&ben, id, PIN).await.body["code"], "wrong_pin");

    // He forgets it. The owner gives him another, which signs him out.
    let path = format!("/api/admin/staff/{id}/pin");
    let reset = cafe.call(&owner, "PUT", &path, Some(json!({ "pin": "331907" }))).await;
    assert_eq!(reset.status, StatusCode::NO_CONTENT, "{}", reset.body);
    assert_eq!(cafe.call(&ben, "GET", "/api/rounds", None).await.status, StatusCode::UNAUTHORIZED);
    assert_eq!(cafe.sign_in(&ben, id, "331907").await.status, StatusCode::NO_CONTENT);
}

#[tokio::test]
async fn every_change_is_in_the_log_with_what_it_was_before() {
    let cafe = cafe().await;
    let (owner, aina) = cafe.person("Aina", Role::Owner).await;
    let dearer = cafe.edited(cafe.nasi, "priceSen", json!(1990)).await;
    cafe.call(&owner, "PUT", &format!("/api/menu/items/{}", cafe.nasi), Some(dearer)).await;
    let mut settings = cafe.call(&owner, "GET", "/api/admin/settings", None).await.body;
    settings["serviceChargeBp"] = json!(1000);
    cafe.call(&owner, "PUT", "/api/admin/settings", Some(settings)).await;
    let round = cafe.order(&cafe.guest().await).await;
    step(&cafe, &owner, &round, "cancel").await;

    let entries = log(&cafe, &owner).await;
    let find = |action: &str| {
        entries.iter().find(|e| e["action"] == action).unwrap_or_else(|| panic!("no {action}"))
    };
    let dish = find("dish.edited");
    assert_eq!((&dish["target"], &dish["staffId"]), (&json!("Nasi Lemak"), &json!(aina)));
    assert_eq!(
        (&dish["before"], &dish["after"]),
        (&json!({ "price_sen": "1890" }), &json!({ "price_sen": "1990" }))
    );
    assert_eq!(find("settings.changed")["after"], json!({ "service_charge_bp": "1000" }));
    assert_eq!(find("round.cancelled")["target"], "#1 · 4");
    // Newest first, and nothing for a day when nothing happened.
    assert_eq!(entries[0]["action"], "round.cancelled");
    let empty = cafe.call(&owner, "GET", "/api/admin/audit?date=2020-01-01", None).await.body;
    assert_eq!(empty["entries"], json!([]));
}

#[tokio::test]
async fn nothing_can_change_the_log() {
    let cafe = cafe().await;
    let owner = cafe.staff().await;
    let id = log(&cafe, &owner).await[0]["id"].as_str().unwrap().to_owned();
    for method in ["PUT", "PATCH", "DELETE", "POST"] {
        for path in ["/api/admin/audit".to_owned(), format!("/api/admin/audit/{id}")] {
            let status = cafe.call(&owner, method, &path, None).await.status;
            assert!([StatusCode::NOT_FOUND, StatusCode::METHOD_NOT_ALLOWED].contains(&status));
        }
    }
}

#[tokio::test]
async fn another_website_can_not_act_for_a_visitor() {
    let cafe = cafe().await;
    let owner = cafe.staff().await;
    let send = async |site: Option<&str>, method: &str| {
        let mut request = Request::builder().method(method).uri(if method == "GET" {
            "/api/rounds"
        } else {
            "/api/admin/devices/code"
        });
        if let Some(site) = site {
            request = request.header("sec-fetch-site", site);
        }
        finish(cafe.raw(&owner, request, None).await).await.status
    };
    assert_eq!(send(Some("same-origin"), "POST").await, StatusCode::OK);
    assert_eq!(send(None, "POST").await, StatusCode::OK, "older browsers send nothing");
    assert_eq!(send(Some("cross-site"), "POST").await, StatusCode::FORBIDDEN);
    assert_eq!(send(Some("same-site"), "POST").await, StatusCode::FORBIDDEN);
    assert_eq!(send(Some("cross-site"), "GET").await, StatusCode::OK, "reading can't be read back");
}

#[tokio::test]
async fn one_busy_phone_does_not_hold_up_the_room() {
    let cafe = cafe().await;
    let (busy, calm) = (cafe.guest().await, cafe.guest().await);
    let line = Uuid::now_v7();
    let mut slowed = 0;
    for _ in 0..100 {
        let status = cafe.put(&busy, line, cafe.nasi, 1).await.status;
        slowed += u32::from(status == StatusCode::TOO_MANY_REQUESTS);
    }
    assert_eq!(slowed, 60);
    assert_eq!(cafe.put(&calm, Uuid::now_v7(), cafe.nasi, 1).await.status, StatusCode::OK);
}

#[tokio::test]
async fn two_hundred_phones_on_one_wifi_are_all_served() {
    let cafe = cafe().await;
    for i in 0..200 {
        let phone = cafe.guest_at(&(i % 12 + 1).to_string()).await;
        let line = Uuid::now_v7();
        for quantity in 1..=3 {
            // At most 50 lines in one basket, so each phone tidies up.
            let reply = cafe.put(&phone, line, cafe.nasi, quantity).await;
            assert_eq!(reply.status, StatusCode::OK, "{}", reply.body);
        }
    }
}

#[tokio::test]
async fn the_old_counter_key_opens_nothing() {
    let cafe = support::cafe_with(&[("COUNTER_KEY", "counter-secret")]).await;
    let old = json!({ "key": "counter-secret" });
    let reply = cafe.call(&Person::default(), "POST", "/api/staff/sign-in", Some(old)).await;
    assert_eq!(reply.status, StatusCode::BAD_REQUEST);
    assert!(!reply.headers.contains_key("set-cookie"));
}
