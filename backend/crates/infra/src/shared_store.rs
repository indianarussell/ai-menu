use std::{
    collections::HashMap,
    sync::Mutex,
    time::{Duration, Instant},
};

use application::{BusError, SharedStore};
use async_trait::async_trait;
use redis::AsyncCommands;

use crate::redis_link::{RedisLink, within};

/// One process only. For local development and tests.
#[derive(Default)]
pub struct MemoryStore(Mutex<HashMap<String, (String, Instant)>>);

impl MemoryStore {
    fn change<T>(
        &self,
        work: impl FnOnce(&mut HashMap<String, (String, Instant)>) -> T,
    ) -> Result<T, BusError> {
        let mut map = self.0.lock().map_err(|_| BusError("shared store".into()))?;
        let now = Instant::now();
        map.retain(|_, (_, until)| *until > now);
        Ok(work(&mut map))
    }
}

#[async_trait]
impl SharedStore for MemoryStore {
    async fn count(&self, key: &str, ttl_seconds: u64) -> Result<u64, BusError> {
        self.change(|map| {
            let until = Instant::now() + Duration::from_secs(ttl_seconds);
            let entry = map.entry(key.to_owned()).or_insert_with(|| ("0".into(), until));
            let count = entry.0.parse::<u64>().unwrap_or(0) + 1;
            entry.0 = count.to_string();
            count
        })
    }

    async fn get(&self, key: &str) -> Result<Option<String>, BusError> {
        self.change(|map| map.get(key).map(|(value, _)| value.clone()))
    }

    async fn put(&self, key: &str, value: &str, ttl_seconds: u64) -> Result<(), BusError> {
        let until = Instant::now() + Duration::from_secs(ttl_seconds);
        self.change(|map| {
            map.insert(key.to_owned(), (value.to_owned(), until));
        })
    }
}

pub struct RedisStore {
    link: RedisLink,
    prefix: String,
}

impl RedisStore {
    pub fn new(link: RedisLink, prefix: String) -> Self {
        Self { link, prefix }
    }

    fn key(&self, key: &str) -> String {
        format!("{}{key}", self.prefix)
    }
}

#[async_trait]
impl SharedStore for RedisStore {
    async fn count(&self, key: &str, ttl_seconds: u64) -> Result<u64, BusError> {
        let mut connection = self.link.connection().await?;
        let key = self.key(key);
        let count: u64 = within(connection.incr(&key, 1)).await?;
        if count == 1 {
            // A crash between the two commands would leave a counter that never
            // resets, so only the first count carries that small risk.
            let seconds = i64::try_from(ttl_seconds).unwrap_or(i64::MAX);
            let _: bool = within(connection.expire(&key, seconds)).await?;
        }
        Ok(count)
    }

    async fn get(&self, key: &str) -> Result<Option<String>, BusError> {
        let mut connection = self.link.connection().await?;
        within(connection.get(self.key(key))).await
    }

    async fn put(&self, key: &str, value: &str, ttl_seconds: u64) -> Result<(), BusError> {
        let mut connection = self.link.connection().await?;
        within(connection.set_ex(self.key(key), value, ttl_seconds)).await
    }
}
