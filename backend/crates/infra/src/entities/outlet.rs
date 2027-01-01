use domain::{DayEndHour, Outlet, OutletCode, OutletId, OutletName, RepoError, Service};
use sea_orm::{
    ActiveValue::{NotSet, Set},
    entity::prelude::*,
};

use super::{corrupt, from_ms, parsed, to_ms};

#[derive(Clone, Debug, PartialEq, Eq, DeriveEntityModel)]
#[sea_orm(table_name = "outlets")]
pub struct Model {
    #[sea_orm(primary_key, auto_increment = false)]
    pub id: Uuid,
    #[sea_orm(column_type = "String(StringLen::N(40))", unique)]
    pub code: String,
    #[sea_orm(column_type = "String(StringLen::N(80))")]
    pub name: String,
    #[sea_orm(column_type = "String(StringLen::N(64))")]
    pub timezone: String,
    pub day_end_hour: i32,
    pub menu_version: i64,
    pub service_mode: String,
    pub extra_minutes: i32,
    pub service_until: Option<i64>,
    pub last_bill_number: i64,
    pub created_at: i64,
    pub version: i32,
}

#[derive(Copy, Clone, Debug, EnumIter, DeriveRelation)]
pub enum Relation {}

impl ActiveModelBehavior for ActiveModel {}

impl TryFrom<Model> for Outlet {
    type Error = RepoError;

    fn try_from(row: Model) -> Result<Self, RepoError> {
        Ok(Self {
            id: OutletId(row.id),
            code: OutletCode::new(&row.code).map_err(|_| corrupt("outlets.code", &row.code))?,
            name: OutletName::new(&row.name).map_err(|_| corrupt("outlets.name", &row.name))?,
            timezone: row
                .timezone
                .parse()
                .map_err(|_| corrupt("outlets.timezone", &row.timezone))?,
            day_end: u8::try_from(row.day_end_hour)
                .ok()
                .and_then(|hour| DayEndHour::new(hour).ok())
                .ok_or_else(|| corrupt("outlets.day_end_hour", row.day_end_hour))?,
            menu_version: row.menu_version,
            service: Service {
                mode: parsed("outlets.service_mode", &row.service_mode)?,
                extra_minutes: row.extra_minutes,
                until: row.service_until.map(from_ms).transpose()?,
            },
            created_at: from_ms(row.created_at)?,
            version: row.version,
        })
    }
}

impl From<&Outlet> for ActiveModel {
    fn from(outlet: &Outlet) -> Self {
        Self {
            id: Set(outlet.id.0),
            code: Set(outlet.code.as_str().to_owned()),
            name: Set(outlet.name.as_str().to_owned()),
            timezone: Set(outlet.timezone.name().to_owned()),
            day_end_hour: Set(i32::from(outlet.day_end.get())),
            menu_version: Set(outlet.menu_version),
            service_mode: Set(outlet.service.mode.as_str().into()),
            extra_minutes: Set(outlet.service.extra_minutes),
            service_until: Set(outlet.service.until.map(to_ms)),
            // Only the billing code touches it.
            last_bill_number: NotSet,
            created_at: Set(to_ms(outlet.created_at)),
            version: Set(outlet.version),
        }
    }
}
