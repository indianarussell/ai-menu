use application::waiter::Question;
use axum::{Json, extract::State};
use chrono::Utc;
use serde::{Deserialize, Serialize};
use utoipa::ToSchema;
use uuid::Uuid;

use crate::{
    ApiError, AppState,
    choices::LanguageCode,
    cookies::Guest,
    error::{Body, ErrorBody},
    menu::MoodName,
};

/// Only a message. The server knows the basket and writes the instructions.
#[derive(Deserialize, ToSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct MessageInput {
    #[schema(max_length = 500)]
    pub message: String,
    /// The weather picked in the menu, if the diner changed it.
    pub mood: Option<MoodName>,
    /// What the diner reads the menu in.
    pub language: LanguageCode,
}

#[derive(Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct AddedItem {
    pub dish_id: Uuid,
    pub name: String,
    pub unit_price_sen: i64,
    pub quantity: u32,
    pub note: String,
}

#[derive(Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct RemovedItem {
    pub line_id: String,
    pub name: String,
    pub unit_price_sen: i64,
    pub quantity: u32,
}

#[derive(Clone, Copy, Serialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum Mode {
    /// The AI model answered.
    Live,
    /// The built-in rules answered.
    Basic,
}

#[derive(Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct ReplyBody {
    pub text: String,
    pub added_items: Vec<AddedItem>,
    pub removed_items: Vec<RemovedItem>,
    pub suggested_item_ids: Vec<Uuid>,
    pub mode: Mode,
}

#[utoipa::path(post, path = "/api/guest/ai/messages", tag = "guest", request_body = MessageInput,
    responses((status = 200, body = ReplyBody), (status = 400, body = ErrorBody),
              (status = 401, body = ErrorBody), (status = 429, body = ErrorBody)))]
pub async fn ask(
    guest: Guest,
    State(state): State<AppState>,
    Body(input): Body<MessageInput>,
) -> Result<Json<ReplyBody>, ApiError> {
    let here = state.app.here(Utc::now()).await?;
    let question = Question {
        guest_hash: guest.hash,
        message: input.message,
        mood: input.mood.map(Into::into),
        language: input.language.into(),
    };
    let (reply, live) = state.app.ask_waiter(&here, question).await?;
    Ok(Json(ReplyBody {
        text: reply.text,
        added_items: reply
            .added
            .into_iter()
            .map(|a| AddedItem {
                dish_id: a.dish.0,
                name: a.name,
                unit_price_sen: a.unit_price.sen(),
                quantity: a.quantity,
                note: a.note,
            })
            .collect(),
        removed_items: reply
            .removed
            .into_iter()
            .map(|r| RemovedItem {
                line_id: r.line_id,
                name: r.name,
                unit_price_sen: r.unit_price.sen(),
                quantity: r.quantity,
            })
            .collect(),
        suggested_item_ids: reply.suggested.into_iter().map(|d| d.0).collect(),
        mode: if live { Mode::Live } else { Mode::Basic },
    }))
}
