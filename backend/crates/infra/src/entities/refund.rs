use sea_orm::entity::prelude::*;

#[derive(Clone, Debug, PartialEq, Eq, DeriveEntityModel)]
#[sea_orm(table_name = "refunds")]
pub struct Model {
    #[sea_orm(primary_key, auto_increment = false)]
    pub id: Uuid,
    pub outlet_id: Uuid,
    pub bill_id: Uuid,
    pub payment_id: Uuid,
    pub shift_id: Uuid,
    pub method: String,
    pub amount_sen: i64,
    pub rounding_sen: i64,
    pub is_undo: bool,
    pub reason: String,
    pub given_by: Uuid,
    pub approved_by: Option<Uuid>,
    pub business_date: Date,
    pub created_at: i64,
}

#[derive(Copy, Clone, Debug, EnumIter, DeriveRelation)]
pub enum Relation {}

impl ActiveModelBehavior for ActiveModel {}
