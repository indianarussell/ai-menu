use domain::{
    AuditAction, Channel, DomainEvent, Outlet, OutletName, OutletSettings, Permission, RepoError,
};

use crate::{Actor, App, AppError, Here, app::event, audit::Changes};

impl App {
    /// Saves for today onwards. Earlier days keep the rates they had.
    pub async fn save_settings(
        &self,
        here: &Here,
        actor: &Actor,
        seen: i32,
        name: &str,
        settings: OutletSettings,
    ) -> Result<(), AppError> {
        actor.must(Permission::ManageOutlet)?;
        if here.outlet.version != seen {
            return Err(RepoError::VersionConflict.into());
        }
        let outlet = Outlet { name: OutletName::new(name)?, ..here.outlet.clone() };
        let rows = settings.checked()?.to_rows(here.date);
        let tx = self.uow.begin().await?;
        let saved = tx.outlets().update(&outlet).await?;
        tx.settings().put(outlet.id, &rows).await?;
        let values = |rows: Vec<domain::SettingRow>| -> Vec<(String, String)> {
            rows.into_iter().map(|row| (row.key, row.value)).collect()
        };
        let changes = Changes::between(values(here.settings.to_rows(here.date)), values(rows))
            .changed("name", here.outlet.name.as_str(), saved.name.as_str());
        let entry = here.entry(Some(actor), AuditAction::SettingsChanged, name.trim(), changes);
        tx.audit().append(outlet.id, &entry).await?;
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
