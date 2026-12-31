use domain::{
    Category, CategoryId, Channel, Dish, DishDraft, DishId, DomainEvent, RepoError, text::required,
};
use uuid::Uuid;

use crate::{App, AppError, Here, Transaction, UploadTarget, app::event, retry};

/// `is_available` is separate from the draft: `None` means the editor didn't
/// touch it, so a dish that sold out in the meantime stays sold out.
pub struct DishChange {
    pub draft: DishDraft,
    pub is_available: Option<bool>,
}

/// One photo in two widths, in pixels. The names end in the width, which is
/// how the browser finds the smaller one.
pub const PHOTO_WIDTHS: [u32; 2] = [320, 640];

/// WebP is smaller, but Safari can't make one, so it sends JPEG.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PhotoFormat {
    Webp,
    Jpeg,
}

impl PhotoFormat {
    pub const fn ending(self) -> &'static str {
        match self {
            Self::Webp => "webp",
            Self::Jpeg => "jpg",
        }
    }

    pub const fn content_type(self) -> &'static str {
        match self {
            Self::Webp => "image/webp",
            Self::Jpeg => "image/jpeg",
        }
    }
}

impl App {
    pub async fn add_dish(&self, here: &Here, change: DishChange) -> Result<DishId, AppError> {
        // New dishes go first, as they do today.
        let position = -here.now.timestamp();
        let mut draft = change.draft;
        draft.is_available = change.is_available.unwrap_or(true);
        let dish = Dish::create(DishId::generate(), None, position, draft)?;
        retry::on_busy(|| async {
            let tx = self.uow.begin().await?;
            tx.menu().insert_dish(here.outlet.id, &dish).await?;
            self.menu_changed(here, tx, dish.id.0).await
        })
        .await?;
        Ok(dish.id)
    }

    /// `seen` is the version the editor was opened with.
    pub async fn edit_dish(
        &self,
        here: &Here,
        id: DishId,
        seen: i32,
        change: DishChange,
    ) -> Result<(), AppError> {
        let tx = self.uow.begin().await?;
        let dish = tx.menu().find_dish(here.outlet.id, id).await?.ok_or(RepoError::NotFound)?;
        if dish.version != seen {
            return Err(RepoError::VersionConflict.into());
        }
        let mut draft = change.draft;
        draft.is_available = change.is_available.unwrap_or(dish.details.is_available);
        tx.menu().save_dish(&dish.with(draft)?).await?;
        Ok(self.menu_changed(here, tx, id.0).await?)
    }

    pub async fn set_available(
        &self,
        here: &Here,
        id: DishId,
        available: bool,
    ) -> Result<(), AppError> {
        retry::on_busy(|| async {
            let tx = self.uow.begin().await?;
            tx.menu().set_available(here.outlet.id, id, available).await?;
            self.menu_changed(here, tx, id.0).await
        })
        .await?;
        Ok(())
    }

    pub async fn archive_dish(&self, here: &Here, id: DishId) -> Result<(), AppError> {
        retry::on_busy(|| async {
            let tx = self.uow.begin().await?;
            tx.menu().archive_dish(here.outlet.id, id).await?;
            self.menu_changed(here, tx, id.0).await
        })
        .await?;
        Ok(())
    }

    pub async fn add_category(&self, here: &Here, name: &str) -> Result<CategoryId, AppError> {
        let name = required("name", name, 60)?;
        let tx = self.uow.begin().await?;
        let last = tx.menu().categories(here.outlet.id).await?.iter().map(|c| c.position).max();
        let category =
            Category { id: CategoryId::generate(), name, position: last.unwrap_or(-1) + 1 };
        tx.menu().insert_category(here.outlet.id, &category).await?;
        self.menu_changed(here, tx, category.id.0).await?;
        Ok(category.id)
    }

    pub async fn rename_category(
        &self,
        here: &Here,
        id: CategoryId,
        name: &str,
    ) -> Result<(), AppError> {
        let name = required("name", name, 60)?;
        let tx = self.uow.begin().await?;
        tx.menu().rename_category(here.outlet.id, id, &name).await?;
        Ok(self.menu_changed(here, tx, id.0).await?)
    }

    /// Where the browser should send each size of a new photo.
    pub fn photo_targets(
        &self,
        here: &Here,
        format: PhotoFormat,
    ) -> Result<Vec<(u32, UploadTarget)>, AppError> {
        let storage =
            self.storage.as_ref().ok_or_else(|| crate::StorageError("not set up".into()))?;
        let id = Uuid::now_v7().simple().to_string();
        PHOTO_WIDTHS
            .iter()
            .map(|width| {
                let name = format!("{id}-{width}.{}", format.ending());
                Ok((*width, storage.upload_target(&name, format.content_type(), here.now)?))
            })
            .collect()
    }

    async fn menu_changed(
        &self,
        here: &Here,
        tx: Box<dyn Transaction>,
        entity: Uuid,
    ) -> Result<(), RepoError> {
        tx.menu().bump_version(here.outlet.id).await?;
        let changed = event(Channel::Menu, DomainEvent::MenuChanged, entity, 0, here.now);
        self.commit(tx, vec![changed], here.now).await
    }
}
