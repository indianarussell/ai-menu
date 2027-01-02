use sea_orm::entity::prelude::*;

#[derive(Clone, Debug, PartialEq, Eq, DeriveEntityModel)]
#[sea_orm(table_name = "print_jobs")]
pub struct Model {
    #[sea_orm(primary_key, auto_increment = false)]
    pub id: Uuid,
    pub outlet_id: Uuid,
    pub printer_id: Uuid,
    pub kind: String,
    pub round_id: Uuid,
    pub ticket_id: Uuid,
    pub station_id: Option<Uuid>,
    pub label: String,
    #[sea_orm(column_type = "Text")]
    pub body: String,
    pub is_copy: bool,
    pub is_duplicate: bool,
    pub is_backup: bool,
    pub status: String,
    pub trouble: Option<String>,
    pub claimed_until: Option<i64>,
    pub handled_at: Option<i64>,
    pub created_at: i64,
    pub version: i32,
}

#[derive(Copy, Clone, Debug, EnumIter, DeriveRelation)]
pub enum Relation {}

impl ActiveModelBehavior for ActiveModel {}
