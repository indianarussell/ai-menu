use sea_orm::entity::prelude::*;

#[derive(Clone, Debug, PartialEq, Eq, DeriveEntityModel)]
#[sea_orm(table_name = "menu_items")]
pub struct Model {
    #[sea_orm(primary_key, auto_increment = false)]
    pub id: Uuid,
    pub outlet_id: Uuid,
    pub category_id: Uuid,
    pub legacy_id: Option<String>,
    pub name: String,
    #[sea_orm(column_type = "Text")]
    pub description: String,
    pub price_sen: i64,
    pub prep_minutes: i32,
    pub remarks: String,
    pub halal_status: String,
    pub allergens_recorded: bool,
    pub tax_class: String,
    pub photo_url: Option<String>,
    pub icon: String,
    pub tint_from: String,
    pub tint_to: String,
    pub is_best_seller: bool,
    pub is_today_special: bool,
    pub is_available: bool,
    pub position: i64,
    pub archived_at: Option<i64>,
    pub station_id: Option<Uuid>,
    #[sea_orm(column_type = "Text", nullable)]
    pub extras: Option<String>,
    pub version: i32,
}

#[derive(Copy, Clone, Debug, EnumIter, DeriveRelation)]
pub enum Relation {}

impl ActiveModelBehavior for ActiveModel {}
