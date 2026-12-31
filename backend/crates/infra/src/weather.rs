use std::sync::Arc;

use application::{SharedStore, WeatherSource};
use async_trait::async_trait;
use domain::{Mood, ai_waiter::Weather};
use serde::{Deserialize, Serialize};

const KEEP_SECONDS: u64 = 15 * 60;
/// After a failure, wait before asking again.
const REST_SECONDS: u64 = 60;

/// Open-Meteo, asked once per 15 minutes for the whole outlet.
pub struct OpenMeteo {
    http: reqwest::Client,
    store: Arc<dyn SharedStore>,
    base_url: String,
}

#[derive(Serialize, Deserialize)]
struct Reading {
    temp_c: i32,
    humidity: i32,
    code: i32,
}

#[derive(Deserialize)]
struct Answer {
    current: Current,
}

#[derive(Deserialize)]
struct Current {
    temperature_2m: f64,
    relative_humidity_2m: f64,
    weather_code: i32,
}

impl OpenMeteo {
    pub fn new(http: reqwest::Client, store: Arc<dyn SharedStore>) -> Self {
        Self::at(http, store, "https://api.open-meteo.com")
    }

    /// Another address, for tests.
    pub fn at(http: reqwest::Client, store: Arc<dyn SharedStore>, base_url: &str) -> Self {
        Self { http, store, base_url: base_url.into() }
    }

    async fn fetch(&self, latitude: f64, longitude: f64) -> Result<Reading, reqwest::Error> {
        let url = format!(
            "{}/v1/forecast?latitude={latitude}&longitude={longitude}&current=temperature_2m,relative_humidity_2m,weather_code",
            self.base_url
        );
        let answer: Answer = self
            .http
            .get(url)
            .timeout(std::time::Duration::from_secs(4))
            .send()
            .await?
            .error_for_status()?
            .json()
            .await?;
        Ok(Reading {
            temp_c: whole(answer.current.temperature_2m),
            humidity: whole(answer.current.relative_humidity_2m),
            code: answer.current.weather_code,
        })
    }
}

/// Rounds a temperature or percentage. Both are small, so nothing is lost.
#[allow(clippy::cast_possible_truncation)]
fn whole(value: f64) -> i32 {
    value.clamp(-100.0, 100.0).round() as i32
}

#[async_trait]
impl WeatherSource for OpenMeteo {
    async fn current(
        &self,
        latitude: f64,
        longitude: f64,
        label: &str,
        local_hour: u32,
    ) -> Result<Weather, String> {
        let key = format!("weather:{latitude:.2}:{longitude:.2}");
        let stored = self.store.get(&key).await.ok().flatten();
        let reading = match stored.as_deref() {
            Some("down") => return Err("resting after a failure".into()),
            Some(text) => serde_json::from_str(text).map_err(|e| e.to_string())?,
            None => match self.fetch(latitude, longitude).await {
                Ok(reading) => {
                    let text = serde_json::to_string(&reading).unwrap_or_default();
                    let _ = self.store.put(&key, &text, KEEP_SECONDS).await;
                    reading
                }
                Err(error) => {
                    let _ = self.store.put(&key, "down", REST_SECONDS).await;
                    return Err(error.to_string());
                }
            },
        };
        let (condition, mood) = describe(reading.code, reading.temp_c, local_hour);
        Ok(Weather {
            condition: condition.into(),
            mood,
            temp_c: reading.temp_c,
            humidity: reading.humidity,
            location_label: label.into(),
            is_live: true,
        })
    }
}

/// Codes from the World Meteorological Organization, in the words the menu
/// has always used.
fn describe(code: i32, temp_c: i32, hour: u32) -> (&'static str, Mood) {
    let raining = matches!(code, 51..=57 | 61..=67 | 80..=82 | 95..=99);
    if raining {
        ("Rainy & Cool", Mood::Rainy)
    } else if temp_c >= 30 {
        ("Hot & Sunny", Mood::Hot)
    } else if !(6..18).contains(&hour) {
        ("Evening Breeze", Mood::Evening)
    } else if code <= 2 {
        ("Warm & Bright", Mood::Hot)
    } else {
        ("Warm & Breezy", Mood::Evening)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn weather_words_match_the_old_menu() {
        for (code, temp, hour, expected) in [
            (63, 31, 12, "Rainy & Cool"),
            (1, 33, 20, "Hot & Sunny"),
            (3, 27, 20, "Evening Breeze"),
            (1, 27, 10, "Warm & Bright"),
            (3, 27, 10, "Warm & Breezy"),
        ] {
            assert_eq!(describe(code, temp, hour).0, expected);
        }
    }
}
