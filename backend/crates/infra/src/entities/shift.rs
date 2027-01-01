use sea_orm::entity::prelude::*;

#[derive(Clone, Debug, PartialEq, Eq, DeriveEntityModel)]
#[sea_orm(table_name = "shifts")]
pub struct Model {
    #[sea_orm(primary_key, auto_increment = false)]
    pub id: Uuid,
    pub outlet_id: Uuid,
    /// Holds the drawer while the shift is open, so there is only one.
    pub open_drawer_key: Option<String>,
    pub status: String,
    pub float_sen: i64,
    pub opened_by: Uuid,
    pub opened_at: i64,
    pub business_date: Date,
    pub counted_sen: Option<i64>,
    pub counted_by: Option<Uuid>,
    pub counted_at: Option<i64>,
    #[sea_orm(column_type = "Text", nullable)]
    pub report: Option<String>,
    pub closed_at: Option<i64>,
    pub version: i32,
}

#[derive(Copy, Clone, Debug, EnumIter, DeriveRelation)]
pub enum Relation {}

impl ActiveModelBehavior for ActiveModel {}
