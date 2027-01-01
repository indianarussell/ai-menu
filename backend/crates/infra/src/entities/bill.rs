use sea_orm::entity::prelude::*;

#[derive(Clone, Debug, PartialEq, Eq, DeriveEntityModel)]
#[sea_orm(table_name = "bills")]
pub struct Model {
    #[sea_orm(primary_key, auto_increment = false)]
    pub id: Uuid,
    pub outlet_id: Uuid,
    pub table_session_id: Uuid,
    pub bill_number: i64,
    pub label: String,
    pub is_takeaway: bool,
    pub status: String,
    #[sea_orm(column_type = "Text")]
    pub pricing: String,
    #[sea_orm(column_type = "Text")]
    pub lines: String,
    #[sea_orm(column_type = "Text", nullable)]
    pub discount: Option<String>,
    pub gross_sen: i64,
    pub discount_sen: i64,
    pub net_sen: i64,
    pub service_charge_sen: i64,
    #[sea_orm(column_type = "Text")]
    pub taxes: String,
    pub total_sen: i64,
    pub split_kind: String,
    #[sea_orm(column_type = "Text")]
    pub parts: String,
    pub rounding_sen: i64,
    pub business_date: Date,
    pub issued_by: Option<Uuid>,
    pub issued_at: i64,
    pub settled_at: Option<i64>,
    pub settled_on: Option<Date>,
    pub settled_shift_id: Option<Uuid>,
    pub version: i32,
}

#[derive(Copy, Clone, Debug, EnumIter, DeriveRelation)]
pub enum Relation {}

impl ActiveModelBehavior for ActiveModel {}
