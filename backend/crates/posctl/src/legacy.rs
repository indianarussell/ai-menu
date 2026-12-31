//! The old system's JSON, field by field. Only what the import needs.

use std::error::Error;

use chrono::{DateTime, Utc};
use serde::Deserialize;

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Dish {
    pub id: String,
    pub name: String,
    pub category: String,
    pub price: f64,
    pub prep_time: Option<f64>,
    #[serde(default)]
    pub description: String,
    #[serde(default)]
    pub tags: Vec<String>,
    #[serde(default)]
    pub aliases: Vec<String>,
    #[serde(default)]
    pub quick_notes: Vec<String>,
    pub image: Option<String>,
    pub icon_name: Option<String>,
    #[serde(default)]
    pub weather_affinity: Vec<String>,
    pub fallback_tint: Option<String>,
    #[serde(default)]
    pub is_best_seller: bool,
    #[serde(default)]
    pub is_today_special: bool,
    pub available: Option<bool>,
    #[serde(default)]
    pub add_on_remarks: String,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Order {
    pub order_id: String,
    pub order_number: i64,
    pub table_number: i64,
    pub items: Vec<Line>,
    pub total: f64,
    pub status: String,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
    pub counter_note: Option<String>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Line {
    pub menu_item_id: String,
    pub name: String,
    pub unit_price: f64,
    pub quantity: u32,
    #[serde(default)]
    pub note: String,
    pub swapped_from: Option<String>,
}

pub async fn read(url: &str) -> Result<(Vec<Dish>, Vec<Order>), Box<dyn Error>> {
    let (dishes, orders) = infra::legacy::read(url).await?;
    let dishes = parse(&dishes, "dish")?;
    let orders = parse(&orders, "order")?;
    Ok((dishes, orders))
}

fn parse<T: serde::de::DeserializeOwned>(rows: &[String], what: &str) -> Result<Vec<T>, String> {
    (1..)
        .zip(rows)
        .map(|(n, row)| serde_json::from_str(row).map_err(|e| format!("{what} {n}: {e}")))
        .collect()
}
