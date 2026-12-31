//! Reads the old system's two tables. Each row is an ID and a JSON text.

use domain::RepoError;
use sea_orm::{QueryOrder, entity::prelude::*};

use crate::dialect::classify;

mod menu {
    use sea_orm::entity::prelude::*;

    #[derive(Clone, Debug, PartialEq, Eq, DeriveEntityModel)]
    #[sea_orm(table_name = "menu")]
    pub struct Model {
        #[sea_orm(primary_key, auto_increment = false)]
        pub id: String,
        pub position: i64,
        #[sea_orm(column_type = "Text")]
        pub data: String,
    }

    #[derive(Copy, Clone, Debug, EnumIter, DeriveRelation)]
    pub enum Relation {}

    impl ActiveModelBehavior for ActiveModel {}
}

mod orders {
    use sea_orm::entity::prelude::*;

    #[derive(Clone, Debug, PartialEq, Eq, DeriveEntityModel)]
    #[sea_orm(table_name = "orders")]
    pub struct Model {
        #[sea_orm(primary_key)]
        pub id: i32,
        #[sea_orm(column_type = "Text")]
        pub data: String,
    }

    #[derive(Copy, Clone, Debug, EnumIter, DeriveRelation)]
    pub enum Relation {}

    impl ActiveModelBehavior for ActiveModel {}
}

/// The JSON texts of every dish, in menu order, and of every order, oldest first.
pub async fn read(url: &str) -> Result<(Vec<String>, Vec<String>), RepoError> {
    let db = sea_orm::Database::connect(url).await.map_err(classify)?;
    let dishes = menu::Entity::find()
        .order_by_asc(menu::Column::Position)
        .all(&db)
        .await
        .map_err(classify)?;
    let orders =
        orders::Entity::find().order_by_asc(orders::Column::Id).all(&db).await.map_err(classify)?;
    db.close().await.map_err(classify)?;
    Ok((
        dishes.into_iter().map(|row| row.data).collect(),
        orders.into_iter().map(|row| row.data).collect(),
    ))
}
