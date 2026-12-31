use domain::{Channel, DomainEvent, Outlet, OutletName, OutletSettings, RepoError};

use crate::{App, AppError, Here, app::event};

impl App {
    /// Saves for today onwards. Earlier days keep the rates they had.
    pub async fn save_settings(
        &self,
        here: &Here,
        seen: i32,
        name: &str,
        settings: OutletSettings,
    ) -> Result<(), AppError> {
        if here.outlet.version != seen {
            return Err(RepoError::VersionConflict.into());
        }
        let outlet = Outlet { name: OutletName::new(name)?, ..here.outlet.clone() };
        let rows = settings.checked()?.to_rows(here.date);
        let tx = self.uow.begin().await?;
        let saved = tx.outlets().update(&outlet).await?;
        tx.settings().put(outlet.id, &rows).await?;
        let changed = event(
            Channel::Menu,
            DomainEvent::SettingsChanged,
            outlet.id.0,
            saved.version,
            here.now,
        );
        Ok(self.commit(tx, vec![changed], here.now).await?)
    }
}
