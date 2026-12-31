use sea_orm::entity::prelude::*;

#[derive(Clone, Debug, PartialEq, Eq, DeriveEntityModel)]
#[sea_orm(table_name = "audit_entries")]
pub struct Model {
    #[sea_orm(primary_key, auto_increment = false)]
    pub id: Uuid,
    pub outlet_id: Uuid,
    pub actor_id: Option<Uuid>,
    pub approver_id: Option<Uuid>,
    pub device_id: Option<Uuid>,
    pub action: String,
    pub target: String,
    #[sea_orm(column_type = "Text")]
    pub before_values: Option<String>,
    #[sea_orm(column_type = "Text")]
    pub after_values: Option<String>,
    pub business_date: Date,
    pub created_at: i64,
}

#[derive(Copy, Clone, Debug, EnumIter, DeriveRelation)]
pub enum Relation {}

impl ActiveModelBehavior for ActiveModel {}
