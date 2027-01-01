use sea_orm::entity::prelude::*;

#[derive(Clone, Debug, PartialEq, Eq, DeriveEntityModel)]
#[sea_orm(table_name = "order_line_items")]
pub struct Model {
    #[sea_orm(primary_key, auto_increment = false)]
    pub id: Uuid,
    pub round_id: Uuid,
    pub position: i32,
    pub menu_item_id: Uuid,
    pub name: String,
    pub unit_price_sen: i64,
    pub quantity: i32,
    pub note: String,
    pub tax_class: String,
    pub swapped_from: Option<String>,
    pub guest_id: Option<Uuid>,
    #[sea_orm(column_type = "Text", nullable)]
    pub choices: Option<String>,
}

#[derive(Copy, Clone, Debug, EnumIter, DeriveRelation)]
pub enum Relation {}

impl ActiveModelBehavior for ActiveModel {}
