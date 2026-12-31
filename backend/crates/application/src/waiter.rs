use std::time::Duration;

use chrono::Timelike;
use domain::{
    DishId, Mood,
    ai_waiter::{
        self, BasketItem, Context, MAX_MESSAGE, Reply, Weather, accept_proposals, answer_by_rules,
        build_prompt, is_safety_question,
    },
    text::required,
};

use crate::{App, AppError, Here, SuggestionStage};

const MODEL_PATIENCE: Duration = Duration::from_secs(8);
const WINDOW_SECONDS: u64 = 600;
/// Over this, one phone gets the built-in rules, which cost nothing.
const MODEL_MESSAGES_PER_WINDOW: u64 = 20;
/// Over this, one phone is asked to slow down.
const MESSAGES_PER_WINDOW: u64 = 60;

pub struct Question {
    pub guest_hash: String,
    pub table_label: String,
    pub message: String,
    pub basket: Vec<BasketItem>,
    /// The weather the diner picked in the menu's weather switch.
    pub mood: Option<Mood>,
}

impl App {
    /// Answers from the model when it can, and from the built-in rules
    /// otherwise. The flag says whether the model answered.
    pub async fn ask_waiter(
        &self,
        here: &Here,
        question: Question,
    ) -> Result<(Reply, bool), AppError> {
        let message = required("message", &question.message, MAX_MESSAGE)?;
        let asked = self
            .store
            .count(&format!("ai:{}", question.guest_hash), WINDOW_SECONDS)
            .await
            // Without counters the cost can't be limited, so use the rules.
            .unwrap_or(MODEL_MESSAGES_PER_WINDOW + 1);
        if asked > MESSAGES_PER_WINDOW {
            return Err(AppError::SlowDown);
        }

        let menu = self.menu(here).await?;
        let mut weather = self.weather(here).await;
        if let Some(mood) = question.mood {
            weather.mood = mood;
        }
        let since = here.now - chrono::Duration::minutes(10);
        let session = self.uow.session().await?;
        let recent = session
            .suggestions()
            .dishes_since(&question.guest_hash, SuggestionStage::Shown, here.date, since)
            .await?;
        let local_time = here.now.with_timezone(&here.outlet.timezone).format("%H:%M").to_string();
        let context = Context {
            outlet_name: here.outlet.name.as_str(),
            table_label: &question.table_label,
            local_time: &local_time,
            weather: &weather,
            menu: &menu.dishes,
            basket: &question.basket,
            recent: recent.get(..3).unwrap_or(&recent),
        };

        // Halal and allergy questions never reach the model.
        let by_model = if is_safety_question(&message) || asked > MODEL_MESSAGES_PER_WINDOW {
            None
        } else {
            self.ask_model(here, &context, &message).await
        };
        let live = by_model.is_some();
        let reply = by_model.unwrap_or_else(|| answer_by_rules(&message, &context));

        let added: Vec<DishId> = reply.added.iter().map(|a| a.dish).collect();
        let shown: Vec<DishId> = added.iter().chain(&reply.suggested).copied().collect();
        for (dishes, stage) in [(&shown, SuggestionStage::Shown), (&added, SuggestionStage::Added)]
        {
            session
                .suggestions()
                .record(here.outlet.id, &question.guest_hash, dishes, stage, here.date, here.now)
                .await?;
        }
        session.commit().await?;
        Ok((reply, live))
    }

    async fn ask_model(&self, here: &Here, context: &Context<'_>, message: &str) -> Option<Reply> {
        let model = self.ai.as_ref()?;
        let today = self.store.count(&format!("ai-day:{}", here.date), 2 * 86_400).await.ok()?;
        if today > self.ai_daily_limit {
            tracing::warn!(today, "daily AI limit reached, using the built-in rules");
            return None;
        }
        let instructions = build_prompt(context);
        match tokio::time::timeout(MODEL_PATIENCE, model.ask(&instructions, message)).await {
            Ok(Ok(answer)) => Some(accept_proposals(&answer.text, &answer.proposals, context)),
            Ok(Err(error)) => {
                tracing::warn!(%error, "using the built-in rules");
                None
            }
            Err(_) => {
                tracing::warn!("the AI model was too slow, using the built-in rules");
                None
            }
        }
    }

    /// The diner tapped + Add on a suggestion card. Ignored unless this phone
    /// was really shown the dish today.
    pub async fn suggestion_added(
        &self,
        here: &Here,
        guest_hash: &str,
        dish: DishId,
    ) -> Result<(), AppError> {
        let since = here.now - chrono::Duration::hours(12);
        let session = self.uow.session().await?;
        let log = session.suggestions();
        let shown = log.dishes_since(guest_hash, SuggestionStage::Shown, here.date, since).await?;
        if shown.contains(&dish) {
            log.record(
                here.outlet.id,
                guest_hash,
                &[dish],
                SuggestionStage::Added,
                here.date,
                here.now,
            )
            .await?;
        }
        session.commit().await?;
        Ok(())
    }

    /// Never fails: without the weather service it guesses from the clock.
    pub async fn weather(&self, here: &Here) -> Weather {
        let hour = here.now.with_timezone(&here.outlet.timezone).hour();
        let place = &here.settings;
        match self
            .weather
            .current(place.latitude, place.longitude, &place.location_label, hour)
            .await
        {
            Ok(weather) => weather,
            Err(error) => {
                tracing::warn!(error, "weather not available, guessing");
                let evening = !(7..18).contains(&hour);
                ai_waiter::Weather {
                    condition: if evening { "Evening Breeze" } else { "Hot & Sunny" }.into(),
                    mood: if evening { Mood::Evening } else { Mood::Hot },
                    temp_c: if evening { 27 } else { 33 },
                    humidity: if evening { 78 } else { 68 },
                    location_label: place.location_label.clone(),
                    is_live: false,
                }
            }
        }
    }
}
