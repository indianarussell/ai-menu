use domain::{
    AuditAction, Category, CategoryId, Channel, Dish, DishDraft, DishId, DomainError, DomainEvent,
    GroupId, OptionGroup, Permission, RepoError, Station, Translated, text::required,
};
use uuid::Uuid;

use crate::{
    Actor, App, AppError, Here, Transaction, UploadTarget,
    app::event,
    audit::{Changes, choice_values, dish_values},
    retry,
};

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

/// Everything a dish may refer to.
pub(crate) struct Book {
    pub groups: Vec<OptionGroup>,
    pub stations: Vec<Station>,
    pub dishes: Vec<Dish>,
}

impl Book {
    async fn open(tx: &dyn Transaction, here: &Here) -> Result<Self, RepoError> {
        let outlet = here.outlet.id;
        Ok(Self {
            groups: tx.menu().groups(outlet).await?,
            stations: tx.kitchen().stations(outlet).await?,
            dishes: tx.menu().dishes(outlet).await?,
        })
    }

    /// The menu as it will be with this dish in it: everything it names has to
    /// exist, and every combo has to stay possible to order.
    fn check(&self, changed: &Dish) -> Result<(), DomainError> {
        let d = &changed.details;
        if d.groups.iter().any(|id| !self.groups.iter().any(|group| group.id == *id)) {
            return Err(DomainError::Invalid { field: "groups" });
        }
        if d.station.is_some_and(|id| !self.stations.iter().any(|station| station.id == id)) {
            return Err(DomainError::Invalid { field: "station" });
        }
        let groups = self.groups.iter().filter(|group| d.groups.contains(&group.id));
        let changed = Dish { groups: groups.cloned().collect(), ..changed.clone() };
        let mut menu = self.dishes.clone();
        menu.retain(|dish| dish.id != changed.id);
        menu.push(changed);
        check_combos(&menu)
    }
}

fn check_combos(menu: &[Dish]) -> Result<(), DomainError> {
    menu.iter().try_for_each(|dish| dish.check_combo(menu))
}

impl App {
    pub async fn add_dish(
        &self,
        here: &Here,
        actor: &Actor,
        change: DishChange,
    ) -> Result<DishId, AppError> {
        actor.must(Permission::EditMenu)?;
        // New dishes go first, as they do today.
        let position = -here.now.timestamp();
        let mut draft = change.draft;
        draft.is_available = change.is_available.unwrap_or(true);
        let dish = Dish::create(DishId::generate(), None, position, draft)?;
        retry::on_busy(|| async {
            let tx = self.uow.begin().await?;
            Book::open(tx.as_ref(), here).await?.check(&dish)?;
            tx.menu().insert_dish(here.outlet.id, &dish).await?;
            let changes = Changes::none().with("price_sen", dish.details.price.sen());
            let entry =
                here.entry(Some(actor), AuditAction::DishAdded, &dish.details.name, changes);
            tx.audit().append(here.outlet.id, &entry).await?;
            Ok::<_, AppError>(self.menu_changed(here, tx, dish.id.0).await?)
        })
        .await?;
        Ok(dish.id)
    }

    /// `seen` is the version the editor was opened with.
    pub async fn edit_dish(
        &self,
        here: &Here,
        actor: &Actor,
        id: DishId,
        seen: i32,
        change: DishChange,
    ) -> Result<(), AppError> {
        actor.must(Permission::EditMenu)?;
        let tx = self.uow.begin().await?;
        let dish = tx.menu().find_dish(here.outlet.id, id).await?.ok_or(RepoError::NotFound)?;
        if dish.version != seen {
            return Err(RepoError::VersionConflict.into());
        }
        let mut draft = change.draft;
        draft.is_available = change.is_available.unwrap_or(dish.details.is_available);
        let changed = dish.with(draft)?;
        let book = Book::open(tx.as_ref(), here).await?;
        book.check(&changed)?;
        tx.menu().save_dish(&changed).await?;
        let changes = Changes::between(
            dish_values(&dish.details, &book),
            dish_values(&changed.details, &book),
        );
        let entry = here.entry(Some(actor), AuditAction::DishEdited, &dish.details.name, changes);
        tx.audit().append(here.outlet.id, &entry).await?;
        Ok(self.menu_changed(here, tx, id.0).await?)
    }

    pub async fn set_available(
        &self,
        here: &Here,
        actor: &Actor,
        id: DishId,
        available: bool,
    ) -> Result<(), AppError> {
        actor.must(Permission::SetAvailability)?;
        retry::on_busy(|| async {
            let tx = self.uow.begin().await?;
            let dish = tx.menu().find_dish(here.outlet.id, id).await?.ok_or(RepoError::NotFound)?;
            tx.menu().set_available(here.outlet.id, id, available).await?;
            // "In stock again" also ends a count that reached zero.
            let counted = tx.menu().portions(here.outlet.id, here.date).await?;
            if available && counted.contains(&(id, 0)) {
                tx.menu().set_portions(here.outlet.id, id, here.date, None).await?;
            }
            let action = if available { AuditAction::DishBack } else { AuditAction::DishSoldOut };
            let entry = here.entry(Some(actor), action, &dish.details.name, Changes::none());
            tx.audit().append(here.outlet.id, &entry).await?;
            self.menu_changed(here, tx, id.0).await
        })
        .await?;
        Ok(())
    }

    pub async fn archive_dish(
        &self,
        here: &Here,
        actor: &Actor,
        id: DishId,
    ) -> Result<(), AppError> {
        actor.must(Permission::EditMenu)?;
        retry::on_busy(|| async {
            let tx = self.uow.begin().await?;
            let dish = tx.menu().find_dish(here.outlet.id, id).await?.ok_or(RepoError::NotFound)?;
            tx.menu().archive_dish(here.outlet.id, id).await?;
            let entry = here.entry(
                Some(actor),
                AuditAction::DishRemoved,
                &dish.details.name,
                Changes::none(),
            );
            tx.audit().append(here.outlet.id, &entry).await?;
            self.menu_changed(here, tx, id.0).await
        })
        .await?;
        Ok(())
    }

    pub async fn add_category(
        &self,
        here: &Here,
        actor: &Actor,
        name: &str,
    ) -> Result<CategoryId, AppError> {
        actor.must(Permission::EditMenu)?;
        let name = required("name", name, 60)?;
        let tx = self.uow.begin().await?;
        let last = tx.menu().categories(here.outlet.id).await?.iter().map(|c| c.position).max();
        let category = Category {
            id: CategoryId::generate(),
            name,
            name_in: Translated::default(),
            position: last.unwrap_or(-1) + 1,
        };
        tx.menu().insert_category(here.outlet.id, &category).await?;
        let entry =
            here.entry(Some(actor), AuditAction::CategoryAdded, &category.name, Changes::none());
        tx.audit().append(here.outlet.id, &entry).await?;
        self.menu_changed(here, tx, category.id.0).await?;
        Ok(category.id)
    }

    pub async fn rename_category(
        &self,
        here: &Here,
        actor: &Actor,
        id: CategoryId,
        name: &str,
        name_in: &Translated,
    ) -> Result<(), AppError> {
        actor.must(Permission::EditMenu)?;
        let name = required("name", name, 60)?;
        let name_in = name_in.checked("name", 60)?;
        let tx = self.uow.begin().await?;
        let categories = tx.menu().categories(here.outlet.id).await?;
        let old = categories.iter().find(|c| c.id == id).ok_or(RepoError::NotFound)?;
        tx.menu().rename_category(here.outlet.id, id, &name, &name_in).await?;
        let changes = Changes::none()
            .changed("name", &old.name, &name)
            .changed("name_ms", &old.name_in.ms, &name_in.ms)
            .changed("name_zh", &old.name_in.zh, &name_in.zh);
        let entry = here.entry(Some(actor), AuditAction::CategoryRenamed, &old.name, changes);
        tx.audit().append(here.outlet.id, &entry).await?;
        Ok(self.menu_changed(here, tx, id.0).await?)
    }

    /// Adds an option group, or changes the one that was read at `version`.
    pub async fn save_group(
        &self,
        here: &Here,
        actor: &Actor,
        group: OptionGroup,
        is_new: bool,
    ) -> Result<(), AppError> {
        actor.must(Permission::EditMenu)?;
        let group = group.checked()?;
        let outlet = here.outlet.id;
        let tx = self.uow.begin().await?;
        let (action, changes, target) = if is_new {
            tx.menu().insert_group(outlet, &group).await?;
            let changes = Changes::none().with("choices", choice_values(&group.choices));
            (AuditAction::OptionAdded, changes, group.name.clone())
        } else {
            let mut book = Book::open(tx.as_ref(), here).await?;
            let old = book.groups.iter().find(|g| g.id == group.id).ok_or(RepoError::NotFound)?;
            let how_many = |group: &OptionGroup| format!("{}–{}", group.min, group.max);
            let changes = Changes::none()
                .changed("name", &old.name, &group.name)
                .changed("how_many", how_many(old), how_many(&group))
                .changed("choices", choice_values(&old.choices), choice_values(&group.choices));
            let target = old.name.clone();
            // A group that now asks for a choice may sit on a dish of a combo.
            let used = book.dishes.iter_mut().flat_map(|dish| &mut dish.groups);
            for copy in used.filter(|copy| copy.id == group.id) {
                copy.clone_from(&group);
            }
            check_combos(&book.dishes)?;
            tx.menu().save_group(&group).await?;
            (AuditAction::OptionEdited, changes, target)
        };
        let entry = here.entry(Some(actor), action, target, changes);
        tx.audit().append(outlet, &entry).await?;
        Ok(self.menu_changed(here, tx, group.id.0).await?)
    }

    /// Dishes that used it go on without it.
    pub async fn remove_group(
        &self,
        here: &Here,
        actor: &Actor,
        id: GroupId,
    ) -> Result<(), AppError> {
        actor.must(Permission::EditMenu)?;
        let tx = self.uow.begin().await?;
        let groups = tx.menu().groups(here.outlet.id).await?;
        let old = groups.iter().find(|group| group.id == id).ok_or(RepoError::NotFound)?;
        tx.menu().archive_group(here.outlet.id, id).await?;
        let action = AuditAction::OptionRemoved;
        let entry = here.entry(Some(actor), action, &old.name, Changes::none());
        tx.audit().append(here.outlet.id, &entry).await?;
        Ok(self.menu_changed(here, tx, id.0).await?)
    }

    /// Where the browser should send each size of a new photo.
    pub fn photo_targets(
        &self,
        here: &Here,
        actor: &Actor,
        format: PhotoFormat,
    ) -> Result<Vec<(u32, UploadTarget)>, AppError> {
        actor.must(Permission::EditMenu)?;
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

    pub(crate) async fn menu_changed(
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
