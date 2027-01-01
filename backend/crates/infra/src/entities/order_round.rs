use sea_orm::entity::prelude::*;

#[derive(Clone, Debug, PartialEq, Eq, DeriveEntityModel)]
#[sea_orm(table_name = "order_rounds")]
pub struct Model {
    #[sea_orm(primary_key, auto_increment = false)]
    pub id: Uuid,
    pub outlet_id: Uuid,
    pub order_number: i64,
    pub business_date: Date,
    pub table_session_id: Option<Uuid>,
    pub table_label: String,
    pub guest_hash: Option<String>,
    pub source: String,
    pub status: String,
    pub counter_note: String,
    pub void_reason: Option<String>,
    pub last_edit_summary: Option<String>,
    pub last_edit_at: Option<i64>,
    pub is_rush: bool,
    pub estimate_minutes: Option<i32>,
    pub bill_id: Option<Uuid>,
    pub is_takeaway: bool,
    pub voided_sen: Option<i64>,
    pub created_at: i64,
    pub updated_at: i64,
    pub version: i32,
}

#[derive(Copy, Clone, Debug, EnumIter, DeriveRelation)]
pub enum Relation {}

impl ActiveModelBehavior for ActiveModel {}
