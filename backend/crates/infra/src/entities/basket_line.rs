use sea_orm::entity::prelude::*;

#[derive(Clone, Debug, PartialEq, Eq, DeriveEntityModel)]
#[sea_orm(table_name = "basket_lines")]
pub struct Model {
    #[sea_orm(primary_key, auto_increment = false)]
    pub id: Uuid,
    pub session_id: Uuid,
    pub guest_id: Uuid,
    pub menu_item_id: Uuid,
    pub quantity: i32,
    pub note: String,
    pub from_ai: bool,
    pub added_at: i64,
    #[sea_orm(column_type = "Text", nullable)]
    pub wanted: Option<String>,
}

#[derive(Copy, Clone, Debug, EnumIter, DeriveRelation)]
pub enum Relation {}

impl ActiveModelBehavior for ActiveModel {}
