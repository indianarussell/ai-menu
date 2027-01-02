use std::sync::{Arc, RwLock};

use chrono::{DateTime, Utc};
use domain::{
    BusinessDate, Category, Channel, Dish, DishId, DomainError, DomainEvent, EventEnvelope,
    OptionGroup, Outlet, OutletCode, OutletSettings, Refusal, RepoError, Service, Station,
    choices::as_shown,
};
use thiserror::Error;
use uuid::Uuid;

use crate::{
    AiModel, EventBus, FileStorage, PinHasher, SharedStore, StorageError, Transaction, UnitOfWork,
    WeatherSource, outbox,
};

#[derive(Debug, Error)]
pub enum AppError {
    #[error(transparent)]
    Repo(#[from] RepoError),
    #[error(transparent)]
    Rule(#[from] DomainError),
    #[error("some dishes can't be ordered")]
    LinesUnavailable(Vec<UnavailableLine>),
    /// The same retry key with a different order in it.
    #[error("this retry key was used for a different request")]
    RetryMismatch,
    #[error("too many requests")]
    SlowDown,
    #[error("this role may not do that")]
    NotAllowed,
    /// A manager has to approve taking this much off an order.
    #[error("needs a manager's approval")]
    ApprovalNeeded { amount: domain::MoneySen },
    #[error("wrong PIN")]
    WrongPin { tries_left: i32 },
    #[error("too many wrong PINs")]
    PinLocked,
    #[error("wrong, used or expired code")]
    WrongCode,
    /// The phone hasn't scanned a table's code.
    #[error("no table yet")]
    NoSeat,
    #[error("this table has been closed")]
    TableClosed,
    /// The code was replaced, or never existed.
    #[error("unknown table code")]
    WrongQr,
    #[error("staff have to open this table")]
    AskStaff,
    #[error("somebody sits at that table")]
    TableTaken,
    #[error("the kitchen takes no orders from phones right now")]
    Paused,
    #[error("somebody at the table already sent this")]
    AlreadySent,
    #[error("no outlet has been set up")]
    NoOutlet,
    #[error(transparent)]
    Storage(#[from] StorageError),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct UnavailableLine {
    /// Position in the request, starting at 0.
    pub index: usize,
    pub dish: DishId,
    /// Empty when the dish no longer exists.
    pub name: String,
    pub reason: Refusal,
}

#[derive(Debug)]
pub struct Menu {
    pub version: i64,
    pub categories: Vec<Category>,
    /// As diners see them; see `as_shown`.
    pub dishes: Vec<Dish>,
    pub groups: Vec<OptionGroup>,
    pub stations: Vec<Station>,
}

/// The outlet, its settings and its trading day, as one request sees them.
#[derive(Clone, Debug)]
pub struct Here {
    pub outlet: Outlet,
    pub settings: Arc<OutletSettings>,
    pub date: BusinessDate,
    pub now: DateTime<Utc>,
}

impl Here {
    /// Normal, busy or paused, at this moment.
    pub fn service(&self) -> Service {
        self.outlet.service.at(self.now)
    }
}

/// A copy that is only good for one version number. Every request reads the
/// current number from the database, so a stale copy is never served, even
/// when another server instance made the change.
struct Versioned<K, T>(RwLock<Option<(K, Arc<T>)>>);

impl<K: PartialEq, T> Versioned<K, T> {
    const fn new() -> Self {
        Self(RwLock::new(None))
    }

    fn get(&self, key: &K) -> Option<Arc<T>> {
        let slot = self.0.read().ok()?;
        slot.as_ref().filter(|(k, _)| k == key).map(|(_, value)| Arc::clone(value))
    }

    fn put(&self, key: K, value: T) -> Arc<T> {
        let value = Arc::new(value);
        if let Ok(mut slot) = self.0.write() {
            *slot = Some((key, Arc::clone(&value)));
        }
        value
    }
}

/// Everything the use cases need. One per server instance.
pub struct App {
    pub uow: Arc<dyn UnitOfWork>,
    pub bus: Arc<dyn EventBus>,
    pub store: Arc<dyn SharedStore>,
    pub weather: Arc<dyn WeatherSource>,
    /// `None` without an API key; the built-in rules answer instead.
    pub ai: Option<Arc<dyn AiModel>>,
    pub storage: Option<Arc<dyn FileStorage>>,
    pub pins: Arc<dyn PinHasher>,
    pub outlet_code: OutletCode,
    pub ai_daily_limit: u64,
    /// By day too, because portions are counted by day.
    menu_copy: Versioned<(i64, BusinessDate), Menu>,
    settings_copy: Versioned<(i32, BusinessDate), OutletSettings>,
}

/// The parts of `App` that differ between deployments.
pub struct Adapters {
    pub uow: Arc<dyn UnitOfWork>,
    pub bus: Arc<dyn EventBus>,
    pub store: Arc<dyn SharedStore>,
    pub weather: Arc<dyn WeatherSource>,
    pub ai: Option<Arc<dyn AiModel>>,
    pub storage: Option<Arc<dyn FileStorage>>,
    pub pins: Arc<dyn PinHasher>,
}

impl App {
    pub fn new(adapters: Adapters, outlet_code: OutletCode, ai_daily_limit: u64) -> Self {
        let Adapters { uow, bus, store, weather, ai, storage, pins } = adapters;
        Self {
            uow,
            bus,
            store,
            weather,
            ai,
            storage,
            pins,
            outlet_code,
            ai_daily_limit,
            menu_copy: Versioned::new(),
            settings_copy: Versioned::new(),
        }
    }

    pub async fn here(&self, now: DateTime<Utc>) -> Result<Here, AppError> {
        let session = self.uow.session().await?;
        let outlet =
            session.outlets().find_by_code(&self.outlet_code).await?.ok_or(AppError::NoOutlet)?;
        let date = outlet.business_date(now);
        let key = (outlet.version, date);
        let settings = match self.settings_copy.get(&key) {
            Some(copy) => copy,
            None => {
                let rows = session.settings().all(outlet.id).await?;
                self.settings_copy.put(key, OutletSettings::from_rows(&rows, date)?)
            }
        };
        Ok(Here { outlet, settings, date, now })
    }

    pub async fn menu(&self, here: &Here) -> Result<Arc<Menu>, AppError> {
        let key = (here.outlet.menu_version, here.date);
        if let Some(copy) = self.menu_copy.get(&key) {
            return Ok(copy);
        }
        let session = self.uow.session().await?;
        let outlet = here.outlet.id;
        let categories = session.menu().categories(outlet).await?;
        let mut dishes = session.menu().dishes(outlet).await?;
        let groups = session.menu().groups(outlet).await?;
        let stations = session.kitchen().stations(outlet).await?;
        for (id, left) in session.menu().portions(outlet, here.date).await? {
            if let Some(dish) = dishes.iter_mut().find(|dish| dish.id == id) {
                dish.portions_left = Some(left);
            }
        }
        let dishes = as_shown(dishes);
        let menu = Menu { version: key.0, categories, dishes, groups, stations };
        Ok(self.menu_copy.put(key, menu))
    }

    /// Saves the events with the change, commits, then tells the other screens.
    pub(crate) async fn commit(
        &self,
        tx: Box<dyn Transaction>,
        events: Vec<EventEnvelope>,
        now: DateTime<Utc>,
    ) -> Result<(), RepoError> {
        for event in &events {
            tx.outbox().append(event).await?;
        }
        tx.commit().await?;
        outbox::publish_committed(self.uow.as_ref(), self.bus.as_ref(), &events, now).await;
        if events.iter().any(|event| event.event == DomainEvent::PrintQueued) {
            self.wake_printing().await;
        }
        Ok(())
    }
}

pub(crate) fn event(
    channel: Channel,
    event: DomainEvent,
    entity_id: Uuid,
    entity_version: i32,
    now: DateTime<Utc>,
) -> EventEnvelope {
    EventEnvelope {
        id: Uuid::now_v7(),
        channel,
        event,
        entity_id,
        entity_version,
        occurred_at: now,
    }
}
