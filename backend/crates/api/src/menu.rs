use application::{
    Menu,
    menu::{DishChange, PhotoFormat},
};
use axum::{
    Json,
    extract::{Path, State},
    http::{HeaderMap, StatusCode, header},
    response::{IntoResponse, Response},
};
use chrono::Utc;
use domain::{CategoryId, Dish, DishDraft, DishId, MoneySen};
use serde::{Deserialize, Serialize};
use utoipa::ToSchema;
use uuid::Uuid;

use crate::{
    ApiError, AppState,
    cookies::Staff,
    error::{Body, ErrorBody},
};

#[derive(Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct MenuBody {
    pub menu_version: i64,
    pub categories: Vec<CategoryBody>,
    pub dishes: Vec<DishBody>,
}

#[derive(Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct CategoryBody {
    pub id: Uuid,
    pub name: String,
}

#[derive(Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct DishBody {
    pub id: Uuid,
    pub category_id: Uuid,
    pub name: String,
    pub description: String,
    #[schema(example = 1890)]
    pub price_sen: i64,
    pub prep_minutes: i32,
    pub tags: Vec<String>,
    pub aliases: Vec<String>,
    /// Free preferences the diner can tap.
    pub note_chips: Vec<String>,
    pub remarks: String,
    /// `null` means nobody has recorded them, not that there are none.
    pub allergens: Option<Vec<String>>,
    pub halal_status: Halal,
    pub tax_class: Tax,
    pub weather_moods: Vec<MoodName>,
    pub photo_url: Option<String>,
    pub icon: String,
    /// Two colours behind the photo or icon.
    pub tint: [String; 2],
    pub is_best_seller: bool,
    pub is_today_special: bool,
    pub is_available: bool,
    pub version: i32,
}

/// Mirrors a domain enum for the API description, so the generated types list
/// the allowed values.
macro_rules! api_enum {
    ($name:ident from $source:path { $($variant:ident),+ }) => {
        #[allow(clippy::enum_variant_names)]
        #[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
        #[serde(rename_all = "snake_case")]
        pub enum $name { $($variant),+ }

        impl From<$source> for $name {
            fn from(value: $source) -> Self {
                use $source as Source;
                match value { $(Source::$variant => Self::$variant),+ }
            }
        }

        impl From<$name> for $source {
            fn from(value: $name) -> Self {
                match value { $($name::$variant => Self::$variant),+ }
            }
        }
    };
}
pub(crate) use api_enum;

api_enum!(Halal from domain::HalalStatus { Certified, MuslimFriendly, NonHalal, Unspecified });
api_enum!(Tax from domain::TaxClass { Fnb, AlcoholTobacco, None });
api_enum!(MoodName from domain::Mood { Hot, Rainy, Evening });

impl From<&Dish> for DishBody {
    fn from(dish: &Dish) -> Self {
        let d = dish.details.clone();
        Self {
            id: dish.id.0,
            category_id: d.category.0,
            name: d.name,
            description: d.description,
            price_sen: d.price.sen(),
            prep_minutes: d.prep_minutes,
            tags: d.tags,
            aliases: d.aliases,
            note_chips: d.note_chips,
            remarks: d.remarks,
            allergens: d.allergens,
            halal_status: d.halal.into(),
            tax_class: d.tax_class.into(),
            weather_moods: d.moods.into_iter().map(Into::into).collect(),
            photo_url: d.photo_url,
            icon: d.icon,
            tint: d.tint.into(),
            is_best_seller: d.is_best_seller,
            is_today_special: d.is_today_special,
            is_available: d.is_available,
            version: dish.version,
        }
    }
}

impl From<&Menu> for MenuBody {
    fn from(menu: &Menu) -> Self {
        Self {
            menu_version: menu.version,
            categories: menu
                .categories
                .iter()
                .map(|c| CategoryBody { id: c.id.0, name: c.name.clone() })
                .collect(),
            dishes: menu.dishes.iter().map(DishBody::from).collect(),
        }
    }
}

/// The live menu. Send the `ETag` back as `If-None-Match` to get an empty 304
/// when nothing has changed.
#[utoipa::path(get, path = "/api/menu", tag = "menu", responses(
    (status = 200, body = MenuBody), (status = 304, description = "Not changed")))]
pub async fn show(State(state): State<AppState>, headers: HeaderMap) -> Result<Response, ApiError> {
    let here = state.app.here(Utc::now()).await?;
    let tag = format!("\"menu-{}\"", here.outlet.menu_version);
    // `contains`, because a proxy may weaken the tag to W/"...".
    let known = headers
        .get(header::IF_NONE_MATCH)
        .and_then(|value| value.to_str().ok())
        .is_some_and(|value| value.contains(&tag));
    let caching = [(header::ETAG, tag), (header::CACHE_CONTROL, "private, no-cache".into())];
    if known {
        return Ok((StatusCode::NOT_MODIFIED, caching).into_response());
    }
    let menu = state.app.menu(&here).await?;
    Ok((caching, Json(MenuBody::from(menu.as_ref()))).into_response())
}

#[derive(Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct DishInput {
    pub category_id: Uuid,
    pub name: String,
    pub description: String,
    pub price_sen: i64,
    pub prep_minutes: i32,
    pub tags: Vec<String>,
    pub aliases: Vec<String>,
    pub note_chips: Vec<String>,
    pub remarks: String,
    pub allergens: Option<Vec<String>>,
    pub halal_status: Halal,
    pub tax_class: Tax,
    pub weather_moods: Vec<MoodName>,
    pub photo_url: Option<String>,
    pub icon: String,
    pub tint: [String; 2],
    pub is_best_seller: bool,
    pub is_today_special: bool,
    /// Leave out unless the editor changed it, so an edit can't put a dish
    /// back on sale that sold out in the meantime.
    pub is_available: Option<bool>,
    /// The version the editor was opened with. Not used for a new dish.
    pub version: Option<i32>,
}

impl From<DishInput> for DishChange {
    fn from(input: DishInput) -> Self {
        Self {
            is_available: input.is_available,
            draft: DishDraft {
                category: CategoryId(input.category_id),
                name: input.name,
                description: input.description,
                price: MoneySen::new(input.price_sen),
                prep_minutes: input.prep_minutes,
                tags: input.tags,
                aliases: input.aliases,
                note_chips: input.note_chips,
                remarks: input.remarks,
                allergens: input.allergens,
                halal: input.halal_status.into(),
                tax_class: input.tax_class.into(),
                moods: input.weather_moods.into_iter().map(Into::into).collect(),
                photo_url: input.photo_url,
                icon: input.icon,
                tint: input.tint.into(),
                is_best_seller: input.is_best_seller,
                is_today_special: input.is_today_special,
                is_available: true,
            },
        }
    }
}

#[derive(Serialize, ToSchema)]
pub struct Created {
    pub id: Uuid,
}

#[utoipa::path(post, path = "/api/menu/items", tag = "menu", request_body = DishInput,
    responses((status = 201, body = Created), (status = 422, body = ErrorBody)))]
pub async fn add(
    _: Staff,
    State(state): State<AppState>,
    Body(input): Body<DishInput>,
) -> Result<(StatusCode, Json<Created>), ApiError> {
    let here = state.app.here(Utc::now()).await?;
    let id = state.app.add_dish(&here, input.into()).await?;
    Ok((StatusCode::CREATED, Json(Created { id: id.0 })))
}

#[utoipa::path(put, path = "/api/menu/items/{id}", tag = "menu", request_body = DishInput,
    params(("id" = Uuid, Path)),
    responses((status = 204), (status = 409, body = ErrorBody), (status = 422, body = ErrorBody)))]
pub async fn edit(
    _: Staff,
    State(state): State<AppState>,
    Path(id): Path<Uuid>,
    Body(input): Body<DishInput>,
) -> Result<StatusCode, ApiError> {
    let seen = input.version.ok_or(ApiError::BadRequest)?;
    let here = state.app.here(Utc::now()).await?;
    state.app.edit_dish(&here, DishId(id), seen, input.into()).await?;
    Ok(StatusCode::NO_CONTENT)
}

/// Hides the dish. Past orders keep its name and price.
#[utoipa::path(delete, path = "/api/menu/items/{id}", tag = "menu",
    params(("id" = Uuid, Path)), responses((status = 204), (status = 404, body = ErrorBody)))]
pub async fn archive(
    _: Staff,
    State(state): State<AppState>,
    Path(id): Path<Uuid>,
) -> Result<StatusCode, ApiError> {
    let here = state.app.here(Utc::now()).await?;
    state.app.archive_dish(&here, DishId(id)).await?;
    Ok(StatusCode::NO_CONTENT)
}

#[derive(Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct Availability {
    pub is_available: bool,
}

/// The sold-out switch. Changes nothing else about the dish.
#[utoipa::path(post, path = "/api/menu/items/{id}/availability", tag = "menu",
    params(("id" = Uuid, Path)), request_body = Availability,
    responses((status = 204), (status = 404, body = ErrorBody)))]
pub async fn availability(
    _: Staff,
    State(state): State<AppState>,
    Path(id): Path<Uuid>,
    Body(input): Body<Availability>,
) -> Result<StatusCode, ApiError> {
    let here = state.app.here(Utc::now()).await?;
    state.app.set_available(&here, DishId(id), input.is_available).await?;
    Ok(StatusCode::NO_CONTENT)
}

#[derive(Deserialize, ToSchema)]
pub struct CategoryInput {
    pub name: String,
}

#[utoipa::path(post, path = "/api/menu/categories", tag = "menu", request_body = CategoryInput,
    responses((status = 201, body = Created)))]
pub async fn add_category(
    _: Staff,
    State(state): State<AppState>,
    Body(input): Body<CategoryInput>,
) -> Result<(StatusCode, Json<Created>), ApiError> {
    let here = state.app.here(Utc::now()).await?;
    let id = state.app.add_category(&here, &input.name).await?;
    Ok((StatusCode::CREATED, Json(Created { id: id.0 })))
}

#[utoipa::path(put, path = "/api/menu/categories/{id}", tag = "menu",
    params(("id" = Uuid, Path)), request_body = CategoryInput,
    responses((status = 204), (status = 404, body = ErrorBody)))]
pub async fn rename_category(
    _: Staff,
    State(state): State<AppState>,
    Path(id): Path<Uuid>,
    Body(input): Body<CategoryInput>,
) -> Result<StatusCode, ApiError> {
    let here = state.app.here(Utc::now()).await?;
    state.app.rename_category(&here, CategoryId(id), &input.name).await?;
    Ok(StatusCode::NO_CONTENT)
}

#[derive(Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct PhotoTarget {
    /// Resize the photo to this width in pixels.
    pub width: u32,
    /// Send the file here with PUT and the matching `Content-Type`.
    pub upload_url: String,
    pub public_url: String,
}

#[derive(Clone, Copy, Deserialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum PhotoKind {
    Webp,
    /// For Safari, which can't make a WebP file.
    Jpeg,
}

#[derive(Deserialize, ToSchema)]
pub struct PhotoInput {
    pub format: PhotoKind,
}

/// Links for uploading one photo in each size. The widest one's `publicUrl`
/// goes into the dish.
#[utoipa::path(post, path = "/api/menu/photos", tag = "menu", request_body = PhotoInput,
    responses((status = 200, body = Vec<PhotoTarget>), (status = 503, body = ErrorBody)))]
pub async fn photo_targets(
    _: Staff,
    State(state): State<AppState>,
    Body(input): Body<PhotoInput>,
) -> Result<Json<Vec<PhotoTarget>>, ApiError> {
    let format = match input.format {
        PhotoKind::Webp => PhotoFormat::Webp,
        PhotoKind::Jpeg => PhotoFormat::Jpeg,
    };
    let here = state.app.here(Utc::now()).await?;
    let targets = state.app.photo_targets(&here, format)?;
    Ok(Json(
        targets
            .into_iter()
            .map(|(width, t)| PhotoTarget {
                width,
                upload_url: t.upload_url,
                public_url: t.public_url,
            })
            .collect(),
    ))
}
