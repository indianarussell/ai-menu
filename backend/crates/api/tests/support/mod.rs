//! A whole server on a temporary SQLite file, with a scripted AI model.
#![allow(dead_code)]

use std::sync::{
    Arc, Mutex,
    atomic::{AtomicUsize, Ordering},
};

use api::{AppState, bus_and_store, router};
use application::{
    Adapters, AiAnswer, AiError, AiModel, PinHasher, UnitOfWork, WeatherSource, staff,
};
use async_trait::async_trait;
use axum::{
    Router,
    body::Body,
    http::{Request, StatusCode, header},
    response::Response,
};
use chrono::Utc;
use domain::{
    Category, CategoryId, DayEndHour, Dish, DishDraft, DishId, HalalStatus, MoneySen, Mood, Outlet,
    OutletId, OutletName, Pin, Role, StaffMember, TaxClass, ai_waiter::Weather,
};
use infra::{Config, Database, pins::Argon2Pins, storage::LocalStorage};
use serde_json::{Value, json};
use tower::ServiceExt;
use uuid::Uuid;

/// Says what the test tells it to, and remembers what it was asked.
#[derive(Default)]
pub struct FakeModel {
    pub answer: Mutex<Option<AiAnswer>>,
    pub asked: Mutex<Vec<(String, String)>>,
    pub calls: AtomicUsize,
}

#[async_trait]
impl AiModel for FakeModel {
    async fn ask(&self, instructions: &str, message: &str) -> Result<AiAnswer, AiError> {
        self.calls.fetch_add(1, Ordering::Relaxed);
        self.asked.lock().unwrap().push((instructions.into(), message.into()));
        self.answer.lock().unwrap().clone().ok_or_else(|| AiError("down".into()))
    }
}

struct FakeWeather;

#[async_trait]
impl WeatherSource for FakeWeather {
    async fn current(&self, _: f64, _: f64, label: &str, _: u32) -> Result<Weather, String> {
        Ok(Weather {
            condition: "Rainy & Cool".into(),
            mood: Mood::Rainy,
            temp_c: 24,
            humidity: 90,
            location_label: label.into(),
            is_live: true,
        })
    }
}

pub struct Cafe {
    pub router: Router,
    pub db: Database,
    pub model: Arc<FakeModel>,
    pub category: Uuid,
    pub nasi: Uuid,
    pub laksa: Uuid,
    pub outlet: OutletId,
    folder: std::path::PathBuf,
}

impl Drop for Cafe {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.folder);
    }
}

/// Everyone's PIN in these tests.
pub const PIN: &str = "480213";

/// Someone with their own cookies.
#[derive(Clone, Default)]
pub struct Person {
    pub cookie: Option<String>,
}

pub struct Reply {
    pub status: StatusCode,
    pub headers: axum::http::HeaderMap,
    pub body: Value,
}

pub async fn cafe() -> Cafe {
    cafe_with(&[]).await
}

pub async fn cafe_with(extra: &[(&str, &str)]) -> Cafe {
    let folder = std::env::temp_dir().join(format!("cafe_{}", Uuid::now_v7().simple()));
    std::fs::create_dir_all(&folder).unwrap();
    let url = format!("sqlite://{}/test.db?mode=rwc", folder.display());
    let config = Config::from_lookup(|name| match name {
        "DATABASE_URL" => Some(url.clone()),
        _ => extra.iter().find(|(k, _)| *k == name).map(|(_, v)| (*v).to_owned()),
    })
    .unwrap();
    let db = Database::open(&url, config.dialect, 8, false).await.unwrap();
    db.migrate_up().await.unwrap();

    let outlet = Outlet {
        id: OutletId::generate(),
        code: config.outlet_code.clone(),
        name: OutletName::new("Test Cafe").unwrap(),
        timezone: chrono_tz::Asia::Kuala_Lumpur,
        day_end: DayEndHour::new(0).unwrap(),
        menu_version: 1,
        created_at: Utc::now(),
        version: 1,
    };
    let category = Category { id: CategoryId::generate(), name: "Mains".into(), position: 0 };
    let tx = db.begin().await.unwrap();
    tx.outlets().insert(&outlet).await.unwrap();
    tx.menu().insert_category(outlet.id, &category).await.unwrap();
    let mut ids = vec![];
    for (name, price) in [("Nasi Lemak", 1890), ("Sarawak Laksa", 1650)] {
        let dish =
            Dish::create(DishId::generate(), None, 0, draft(category.id, name, price)).unwrap();
        tx.menu().insert_dish(outlet.id, &dish).await.unwrap();
        ids.push(dish.id.0);
    }
    tx.commit().await.unwrap();

    let model = Arc::new(FakeModel::default());
    let (bus, store) = bus_and_store(&config).unwrap();
    let photos = Arc::new(LocalStorage::new(folder.join("photos")));
    let adapters = Adapters {
        uow: Arc::new(db.clone()),
        bus,
        store,
        weather: Arc::new(FakeWeather),
        ai: Some(Arc::clone(&model) as Arc<dyn AiModel>),
        storage: Some(Arc::clone(&photos) as _),
        pins: Arc::new(Argon2Pins),
    };
    let state = AppState::with(config, adapters, Some(photos));
    Cafe {
        router: router(state),
        db,
        model,
        category: category.id.0,
        nasi: ids[0],
        laksa: ids[1],
        outlet: outlet.id,
        folder,
    }
}

fn draft(category: CategoryId, name: &str, price: i64) -> DishDraft {
    DishDraft {
        category,
        name: name.into(),
        description: String::new(),
        price: MoneySen::new(price),
        prep_minutes: 10,
        tags: vec![],
        aliases: vec![],
        note_chips: vec![],
        remarks: String::new(),
        allergens: None,
        halal: HalalStatus::Unspecified,
        tax_class: TaxClass::Fnb,
        moods: vec![],
        photo_url: None,
        icon: "fries".into(),
        tint: ("#F6E1C8".into(), "#E9B996".into()),
        is_best_seller: false,
        is_today_special: false,
        is_available: true,
    }
}

impl Cafe {
    pub async fn raw(
        &self,
        who: &Person,
        request: axum::http::request::Builder,
        body: Option<Value>,
    ) -> Response {
        let mut request = request;
        if let Some(cookie) = &who.cookie {
            request = request.header(header::COOKIE, cookie);
        }
        let body = match body {
            Some(json) => {
                request = request.header(header::CONTENT_TYPE, "application/json");
                Body::from(json.to_string())
            }
            None => Body::empty(),
        };
        self.router.clone().oneshot(request.body(body).unwrap()).await.unwrap()
    }

    pub async fn call(&self, who: &Person, method: &str, path: &str, body: Option<Value>) -> Reply {
        let request = Request::builder().method(method).uri(path);
        finish(self.raw(who, request, body).await).await
    }

    pub async fn guest(&self) -> Person {
        let reply = self.call(&Person::default(), "GET", "/api/guest/rounds", None).await;
        Person { cookie: Some(cookie_from(&reply)) }
    }

    /// The owner, on a registered device.
    pub async fn staff(&self) -> Person {
        self.person("Aina", Role::Owner).await.0
    }

    /// Somebody new, signed in on a device of their own.
    pub async fn person(&self, name: &str, role: Role) -> (Person, Uuid) {
        let id = self.hire(name, role, false).await;
        let device = self.new_device().await;
        let reply = self.sign_in(&device, id, PIN).await;
        assert_eq!(reply.status, StatusCode::NO_CONTENT, "{}", reply.body);
        (device, id)
    }

    pub async fn hire(&self, name: &str, role: Role, is_approver: bool) -> Uuid {
        let hash = Argon2Pins.hash(&Pin::new(PIN).unwrap()).await.unwrap();
        let new = StaffMember::new(name, role, is_approver, hash).unwrap();
        let session = self.db.session().await.unwrap();
        session.staff().insert(self.outlet, &new).await.unwrap();
        session.commit().await.unwrap();
        new.id.0
    }

    pub async fn code(&self) -> String {
        staff::setup_code(&self.db, self.outlet, Utc::now()).await.unwrap().0.shown()
    }

    /// A registered tablet that nobody has signed in on. Needs someone hired first.
    pub async fn new_device(&self) -> Person {
        let body = json!({ "code": self.code().await, "deviceName": "Tablet" });
        let reply = self.call(&Person::default(), "POST", "/api/staff/devices", Some(body)).await;
        assert_eq!(reply.status, StatusCode::NO_CONTENT, "{}", reply.body);
        Person { cookie: Some(cookie_from(&reply)) }
    }

    pub async fn sign_in(&self, device: &Person, who: Uuid, pin: &str) -> Reply {
        let body = json!({ "staffId": who, "pin": pin });
        self.call(device, "POST", "/api/staff/sign-in", Some(body)).await
    }

    pub async fn send(&self, who: &Person, key: &str, lines: Value) -> Reply {
        let request = Request::builder()
            .method("POST")
            .uri("/api/guest/rounds")
            .header("idempotency-key", key);
        let body = json!({ "tableLabel": "4", "lines": lines });
        finish(self.raw(who, request, Some(body)).await).await
    }

    /// One Nasi Lemak and one Laksa, sent and returned.
    pub async fn order(&self, who: &Person) -> Value {
        let lines = json!([{ "dishId": self.nasi, "quantity": 1 }, { "dishId": self.laksa, "quantity": 1 }]);
        let reply = self.send(who, &Uuid::now_v7().to_string(), lines).await;
        assert_eq!(reply.status, StatusCode::CREATED, "{}", reply.body);
        reply.body
    }

    pub async fn dish(&self, id: Uuid) -> Value {
        let menu = self.call(&Person::default(), "GET", "/api/menu", None).await.body;
        let dishes = menu["dishes"].as_array().unwrap();
        dishes.iter().find(|d| d["id"] == json!(id)).cloned().unwrap_or(Value::Null)
    }

    /// The dish as the editor would send it back, with one change.
    pub async fn edited(&self, id: Uuid, field: &str, value: Value) -> Value {
        let mut dish = self.dish(id).await;
        dish.as_object_mut().unwrap().remove("isAvailable");
        dish[field] = value;
        dish
    }
}

pub async fn finish(response: Response) -> Reply {
    let (parts, body) = response.into_parts();
    let bytes = axum::body::to_bytes(body, 1 << 20).await.unwrap();
    Reply {
        status: parts.status,
        headers: parts.headers,
        body: serde_json::from_slice(&bytes).unwrap_or(Value::Null),
    }
}

pub fn cookie_from(reply: &Reply) -> String {
    let cookie = reply.headers[header::SET_COOKIE].to_str().unwrap();
    assert!(cookie.contains("HttpOnly") && cookie.contains("SameSite=Lax"), "{cookie}");
    cookie.split(';').next().unwrap().to_owned()
}
