use sea_orm::entity::prelude::*;

#[derive(Clone, Debug, PartialEq, Eq, DeriveEntityModel)]
#[sea_orm(table_name = "payments")]
pub struct Model {
    #[sea_orm(primary_key, auto_increment = false)]
    pub id: Uuid,
    pub outlet_id: Uuid,
    pub round_id: Option<Uuid>,
    pub method: String,
    pub amount_sen: i64,
    pub business_date: Date,
    pub created_at: i64,
    pub bill_id: Option<Uuid>,
    pub shift_id: Option<Uuid>,
    pub part: i32,
    pub rounding_sen: i64,
    pub tendered_sen: Option<i64>,
    pub reference: String,
    pub taken_by: Option<Uuid>,
    pub voided_at: Option<i64>,
    pub voided_by: Option<Uuid>,
    pub void_reason: Option<String>,
}

#[derive(Copy, Clone, Debug, EnumIter, DeriveRelation)]
pub enum Relation {}

impl ActiveModelBehavior for ActiveModel {}
