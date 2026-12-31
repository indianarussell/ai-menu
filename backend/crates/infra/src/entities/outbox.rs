use domain::{EventEnvelope, RepoError};
use sea_orm::{ActiveValue::Set, entity::prelude::*};

use super::{corrupt, from_ms, to_ms};

#[derive(Clone, Debug, PartialEq, Eq, DeriveEntityModel)]
#[sea_orm(table_name = "outbox")]
pub struct Model {
    #[sea_orm(primary_key, auto_increment = false)]
    pub id: Uuid,
    #[sea_orm(column_type = "String(StringLen::N(80))")]
    pub channel: String,
    #[sea_orm(column_type = "String(StringLen::N(64))")]
    pub event: String,
    pub entity_id: Uuid,
    pub entity_version: i32,
    pub occurred_at: i64,
    pub published_at: Option<i64>,
}

#[derive(Copy, Clone, Debug, EnumIter, DeriveRelation)]
pub enum Relation {}

impl ActiveModelBehavior for ActiveModel {}

impl TryFrom<Model> for EventEnvelope {
    type Error = RepoError;

    fn try_from(row: Model) -> Result<Self, RepoError> {
        Ok(Self {
            id: row.id,
            channel: row.channel.parse().map_err(|_| corrupt("outbox.channel", &row.channel))?,
            event: row.event.parse().map_err(|_| corrupt("outbox.event", &row.event))?,
            entity_id: row.entity_id,
            entity_version: row.entity_version,
            occurred_at: from_ms(row.occurred_at)?,
        })
    }
}

impl From<&EventEnvelope> for ActiveModel {
    fn from(event: &EventEnvelope) -> Self {
        Self {
            id: Set(event.id),
            channel: Set(event.channel.to_string()),
            event: Set(event.event.as_str().to_owned()),
            entity_id: Set(event.entity_id),
            entity_version: Set(event.entity_version),
            occurred_at: Set(to_ms(event.occurred_at)),
            published_at: Set(None),
        }
    }
}
