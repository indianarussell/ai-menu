use axum::{Json, extract::State, http::StatusCode};
use chrono::Utc;
use domain::{BasisPoints, OutletSettings, Permission};
use serde::{Deserialize, Serialize};
use utoipa::ToSchema;

use crate::{
    ApiError, AppState,
    bills::Method,
    choices::LanguageCode,
    cookies::Staff,
    error::{Body, ErrorBody},
    kitchen::ServiceBody,
    menu::{MoodName, Tax},
};

#[derive(Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct TaxRate {
    pub class: Tax,
    pub rate_bp: u32,
}

/// What every screen needs to know about the restaurant.
#[derive(Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct OutletBody {
    pub name: String,
    pub address: String,
    pub opening_hours: String,
    pub service_charge_bp: u32,
    /// Empty when there is no SST number. Show no tax line then.
    pub taxes: Vec<TaxRate>,
    /// The prices on the menu already hold the tax.
    pub prices_include_tax: bool,
    pub kitchen_uses_screen: bool,
    pub service: ServiceBody,
}

#[utoipa::path(get, path = "/api/outlet", tag = "menu",
    responses((status = 200, body = OutletBody), (status = 503, body = ErrorBody)))]
pub async fn show(State(state): State<AppState>) -> Result<Json<OutletBody>, ApiError> {
    let here = state.app.here(Utc::now()).await?;
    // What people at a table pay. Takeaway may have no service charge.
    let pricing = here.settings.pricing(false);
    Ok(Json(OutletBody {
        name: here.outlet.name.as_str().to_owned(),
        address: here.settings.address.clone(),
        opening_hours: here.settings.opening_hours.clone(),
        service_charge_bp: pricing.service_charge.map_or(0, BasisPoints::get),
        prices_include_tax: pricing.prices_include_tax,
        taxes: pricing
            .tax
            .into_iter()
            .map(|(class, rate)| TaxRate { class: class.into(), rate_bp: rate.get() })
            .collect(),
        kitchen_uses_screen: here.settings.kitchen_uses_screen,
        service: here.service().into(),
    }))
}

#[derive(Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct WeatherBody {
    pub condition: String,
    pub mood: MoodName,
    pub temp_c: i32,
    pub humidity: i32,
    pub location_label: String,
    /// False when the weather service didn't answer and this is a guess.
    pub is_live: bool,
}

/// Weather at the restaurant. The diner's phone is never asked where it is.
#[utoipa::path(get, path = "/api/weather", tag = "menu",
    responses((status = 200, body = WeatherBody)))]
pub async fn weather(State(state): State<AppState>) -> Result<Json<WeatherBody>, ApiError> {
    let here = state.app.here(Utc::now()).await?;
    let w = state.app.weather(&here).await;
    Ok(Json(WeatherBody {
        condition: w.condition,
        mood: w.mood.into(),
        temp_c: w.temp_c,
        humidity: w.humidity,
        location_label: w.location_label,
        is_live: w.is_live,
    }))
}

#[derive(Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct SettingsBody {
    pub name: String,
    pub address: String,
    pub opening_hours: String,
    pub receipt_note: String,
    pub location_label: String,
    pub latitude: f64,
    pub longitude: f64,
    /// No tax is charged or shown while this is empty.
    pub sst_number: String,
    pub food_tax_bp: u32,
    pub alcohol_tax_bp: u32,
    pub service_charge_bp: u32,
    /// Off: only people at a table pay it.
    pub service_charge_on_takeaway: bool,
    pub prices_include_tax: bool,
    /// Whose last payment is rounded to 5 sen.
    pub rounded_methods: Vec<Method>,
    pub kitchen_uses_screen: bool,
    /// What kitchen tickets are written in, whatever the diner reads.
    pub kitchen_language: LanguageCode,
    /// Off: scanning a free table opens it. On: staff open it first.
    pub staff_open_tables: bool,
    /// A closed table waits for staff to say it is clean.
    pub cleaning_step: bool,
    /// The version these settings were read at.
    pub version: i32,
}

#[utoipa::path(get, path = "/api/admin/settings", tag = "admin",
    responses((status = 200, body = SettingsBody), (status = 401, body = ErrorBody)))]
pub async fn settings(Staff { here, actor }: Staff) -> Result<Json<SettingsBody>, ApiError> {
    actor.must(Permission::ManageOutlet)?;
    let s = here.settings.as_ref().clone();
    Ok(Json(SettingsBody {
        name: here.outlet.name.as_str().to_owned(),
        address: s.address,
        opening_hours: s.opening_hours,
        receipt_note: s.receipt_note,
        location_label: s.location_label,
        latitude: s.latitude,
        longitude: s.longitude,
        sst_number: s.sst_number,
        food_tax_bp: s.food_tax.get(),
        alcohol_tax_bp: s.alcohol_tax.get(),
        service_charge_bp: s.service_charge.get(),
        service_charge_on_takeaway: s.service_charge_on_takeaway,
        prices_include_tax: s.prices_include_tax,
        rounded_methods: s.rounded_methods.into_iter().map(Into::into).collect(),
        kitchen_uses_screen: s.kitchen_uses_screen,
        kitchen_language: s.kitchen_language.into(),
        staff_open_tables: s.staff_open_tables,
        cleaning_step: s.cleaning_step,
        version: here.outlet.version,
    }))
}

/// Applies from today's business date. Earlier days keep their own rates.
#[utoipa::path(put, path = "/api/admin/settings", tag = "admin", request_body = SettingsBody,
    responses((status = 204), (status = 409, body = ErrorBody), (status = 422, body = ErrorBody)))]
pub async fn save_settings(
    Staff { here, actor }: Staff,
    State(state): State<AppState>,
    Body(input): Body<SettingsBody>,
) -> Result<StatusCode, ApiError> {
    let settings = OutletSettings {
        address: input.address,
        opening_hours: input.opening_hours,
        receipt_note: input.receipt_note,
        location_label: input.location_label,
        latitude: input.latitude,
        longitude: input.longitude,
        sst_number: input.sst_number,
        food_tax: BasisPoints::new(input.food_tax_bp)?,
        alcohol_tax: BasisPoints::new(input.alcohol_tax_bp)?,
        service_charge: BasisPoints::new(input.service_charge_bp)?,
        service_charge_on_takeaway: input.service_charge_on_takeaway,
        prices_include_tax: input.prices_include_tax,
        rounded_methods: input.rounded_methods.into_iter().map(Into::into).collect(),
        kitchen_uses_screen: input.kitchen_uses_screen,
        kitchen_language: input.kitchen_language.into(),
        staff_open_tables: input.staff_open_tables,
        cleaning_step: input.cleaning_step,
    };
    state.app.save_settings(&here, &actor, input.version, &input.name, settings).await?;
    Ok(StatusCode::NO_CONTENT)
}
