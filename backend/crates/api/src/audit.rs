use std::collections::BTreeMap;

use application::App;
use axum::{
    Json,
    extract::{Query, State},
};
use chrono::{DateTime, NaiveDate, Utc};
use domain::BusinessDate;
use serde::{Deserialize, Serialize};
use utoipa::{IntoParams, ToSchema};
use uuid::Uuid;

use crate::{ApiError, AppState, cookies::Staff, error::ErrorBody};

#[derive(Deserialize, IntoParams)]
#[serde(rename_all = "camelCase")]
#[into_params(parameter_in = Query)]
pub struct AuditQuery {
    /// A trading day, such as `2026-12-31`. Today when left out.
    pub date: Option<NaiveDate>,
    /// The last entry of the page before.
    pub before: Option<Uuid>,
}

#[derive(Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct AuditBody {
    pub id: Uuid,
    pub at: DateTime<Utc>,
    /// `null` for something done with `posctl`.
    pub staff_id: Option<Uuid>,
    /// The manager who approved it, if one had to.
    pub approver_id: Option<Uuid>,
    pub device_id: Option<Uuid>,
    #[schema(example = "round.voided")]
    pub action: String,
    pub target: String,
    /// Only the values that changed.
    pub before: BTreeMap<String, String>,
    pub after: BTreeMap<String, String>,
}

#[derive(Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct AuditPage {
    pub date: String,
    pub entries: Vec<AuditBody>,
    pub has_more: bool,
}

/// Who did what, one trading day at a time, newest first. Nobody can change it.
#[utoipa::path(get, path = "/api/admin/audit", tag = "admin", params(AuditQuery),
    responses((status = 200, body = AuditPage), (status = 403, body = ErrorBody)))]
pub async fn page(
    Staff { here, actor }: Staff,
    State(state): State<AppState>,
    Query(query): Query<AuditQuery>,
) -> Result<Json<AuditPage>, ApiError> {
    let date = query.date.map_or(here.date, BusinessDate::from_date);
    let entries = state.app.audit_page(&here, &actor, date, query.before).await?;
    let values = |json: Option<String>| {
        json.and_then(|text| serde_json::from_str(&text).ok()).unwrap_or_default()
    };
    Ok(Json(AuditPage {
        date: date.to_string(),
        has_more: entries.len() as u64 == App::AUDIT_PAGE,
        entries: entries
            .into_iter()
            .map(|entry| AuditBody {
                id: entry.id,
                at: entry.at,
                staff_id: entry.actor.map(|s| s.0),
                approver_id: entry.approver.map(|s| s.0),
                device_id: entry.device.map(|d| d.0),
                action: entry.action.as_str().to_owned(),
                target: entry.target,
                before: values(entry.before),
                after: values(entry.after),
            })
            .collect(),
    }))
}
