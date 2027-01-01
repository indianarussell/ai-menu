//! The kitchen screen, rush, portions, stations, and busy or paused.

use chrono::Duration;
use domain::{
    AuditAction, Channel, DishId, DomainEvent, OrderRound, Permission, RepoError, RoundId,
    RoundStatus, Service, ServiceMode, Station, StationId, Ticket, TicketId,
};

use crate::{
    Actor, App, AppError, Here,
    app::event,
    audit::Changes,
    orders::{make_ready, round_events},
    retry,
};

/// Forgotten tickets from yesterday neither fill the screen nor the queue.
pub(crate) const OLDEST_TICKET_HOURS: i64 = 12;

#[derive(Debug)]
pub struct KitchenView {
    pub stations: Vec<Station>,
    /// Each with the order it belongs to. Rush first, then oldest first.
    pub tickets: Vec<(Ticket, OrderRound)>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TicketAction {
    Start,
    Ready,
    /// The kitchen has seen that it was cancelled.
    Dismiss,
}

impl App {
    pub async fn kitchen(&self, here: &Here, actor: &Actor) -> Result<KitchenView, AppError> {
        actor.must(Permission::AdvanceRound)?;
        let session = self.uow.session().await?;
        let outlet = here.outlet.id;
        let stations = session.kitchen().stations(outlet).await?;
        let since = here.now - Duration::hours(OLDEST_TICKET_HOURS);
        let open = session.kitchen().open_tickets(outlet, since).await?;
        let mut ids: Vec<RoundId> = open.iter().map(|ticket| ticket.round).collect();
        ids.dedup();
        let rounds = session.rounds().by_ids(outlet, &ids).await?;
        let mut tickets: Vec<(Ticket, OrderRound)> = open
            .into_iter()
            .filter_map(|ticket| {
                let round = rounds.iter().find(|round| round.id == ticket.round)?.clone();
                Some((ticket, round))
            })
            .collect();
        // A stable sort: within each half the oldest stays first.
        tickets.sort_by_key(|(_, round)| !round.is_rush);
        Ok(KitchenView { stations, tickets })
    }

    /// The order follows its tickets: it is being cooked from the first Start,
    /// and ready with the last Ready.
    pub async fn act_on_ticket(
        &self,
        here: &Here,
        actor: &Actor,
        id: TicketId,
        action: TicketAction,
    ) -> Result<(), AppError> {
        actor.must(Permission::AdvanceRound)?;
        let session = self.uow.session().await?;
        let found = session.kitchen().ticket(here.outlet.id, id).await?;
        let round = found.ok_or(RepoError::NotFound)?.round;
        drop(session);
        retry::on_busy(|| self.try_ticket(here, actor, id, round, action)).await
    }

    async fn try_ticket(
        &self,
        here: &Here,
        actor: &Actor,
        id: TicketId,
        round: RoundId,
        action: TicketAction,
    ) -> Result<(), AppError> {
        let outlet = here.outlet.id;
        let tx = self.uow.begin().await?;
        // First, so that two stations that finish together see each other.
        tx.rounds().lock(outlet, round).await?;
        let mut tickets = tx.kitchen().tickets_of(&[round]).await?;
        let mut round = tx.rounds().find(outlet, round).await?.ok_or(RepoError::NotFound)?;
        // A split bill may have moved the ticket to another order meanwhile.
        let ticket = tickets.iter_mut().find(|t| t.id == id).ok_or(RepoError::Busy)?;
        let before = ticket.clone();
        match action {
            TicketAction::Start => ticket.start(here.now)?,
            TicketAction::Ready => ticket.complete(here.now)?,
            TicketAction::Dismiss => ticket.dismiss(here.now)?,
        }
        if *ticket == before {
            return Ok(());
        }
        let changed = ticket.clone();
        let status = round.status;
        if action != TicketAction::Dismiss && status == RoundStatus::Confirmed {
            round.advance(RoundStatus::Preparing, here.now)?;
        }
        if action == TicketAction::Ready && Ticket::all_done(&tickets) {
            make_ready(&mut round, here)?;
        }
        if round.status != status {
            round = tx.rounds().save(&round).await?;
        }
        tx.kitchen().put_tickets(outlet, std::slice::from_ref(&changed)).await?;
        let log = match action {
            TicketAction::Start => Some(AuditAction::RoundStarted),
            TicketAction::Ready => Some(AuditAction::RoundReady),
            TicketAction::Dismiss => None,
        };
        if let Some(log) = log {
            let stations = tx.kitchen().stations(outlet).await?;
            let mut changes = Changes::none();
            if let Some(station) = stations.iter().find(|s| Some(s.id) == changed.station) {
                changes = changes.with("station", &station.name);
            }
            let entry = here.entry(Some(actor), log, target(&round), changes);
            tx.audit().append(outlet, &entry).await?;
        }
        let events = round_events(DomainEvent::RoundChanged, &round, here);
        Ok(self.commit(tx, events, here.now).await?)
    }

    pub async fn set_rush(
        &self,
        here: &Here,
        actor: &Actor,
        id: RoundId,
        is_rush: bool,
    ) -> Result<OrderRound, AppError> {
        actor.must(Permission::SetRush)?;
        retry::on_busy(|| async {
            let tx = self.uow.begin().await?;
            // The last tap wins, so nobody needs the newest version for it.
            tx.rounds().lock(here.outlet.id, id).await?;
            let round = tx.rounds().find(here.outlet.id, id).await?;
            let mut round = round.ok_or(RepoError::NotFound)?;
            round.set_rush(is_rush, here.now)?;
            let saved = tx.rounds().save(&round).await?;
            let changes = Changes::none().with("rush", is_rush);
            let entry = here.entry(Some(actor), AuditAction::RoundRushed, target(&saved), changes);
            tx.audit().append(here.outlet.id, &entry).await?;
            let events = round_events(DomainEvent::RoundChanged, &saved, here);
            self.commit(tx, events, here.now).await?;
            Ok(saved)
        })
        .await
    }

    /// Busy and Paused end by themselves after `for_minutes`.
    pub async fn set_service(
        &self,
        here: &Here,
        actor: &Actor,
        mode: ServiceMode,
        extra_minutes: i32,
        for_minutes: i32,
    ) -> Result<(), AppError> {
        actor.must(Permission::SetBusyMode)?;
        let service = Service::set(mode, extra_minutes, for_minutes, here.now)?;
        let outlet = &here.outlet;
        let tx = self.uow.begin().await?;
        tx.outlets().set_service(outlet.id, service).await?;
        let mut changes =
            Changes::none().changed("service", here.service().mode.as_str(), service.mode.as_str());
        if mode != ServiceMode::Normal {
            changes = changes.with("minutes", for_minutes);
        }
        let name = outlet.name.as_str();
        let entry = here.entry(Some(actor), AuditAction::ServiceChanged, name, changes);
        tx.audit().append(outlet.id, &entry).await?;
        let changed = DomainEvent::ServiceChanged;
        let changed = event(Channel::Menu, changed, outlet.id.0, outlet.version, here.now);
        Ok(self.commit(tx, vec![changed], here.now).await?)
    }

    /// How many of a dish can still be sold today. `None` stops counting.
    pub async fn set_portions(
        &self,
        here: &Here,
        actor: &Actor,
        id: DishId,
        left: Option<u32>,
    ) -> Result<(), AppError> {
        actor.must(Permission::SetAvailability)?;
        if left.is_some_and(|left| left > 9_999) {
            return Err(domain::DomainError::Invalid { field: "portions" }.into());
        }
        retry::on_busy(|| async {
            let tx = self.uow.begin().await?;
            let outlet = here.outlet.id;
            let dish = tx.menu().find_dish(outlet, id).await?.ok_or(RepoError::NotFound)?;
            tx.menu().set_portions(outlet, id, here.date, left).await?;
            let left = left.map_or_else(|| "–".to_owned(), |left| left.to_string());
            let changes = Changes::none().with("portions", left);
            let action = AuditAction::PortionsSet;
            let entry = here.entry(Some(actor), action, &dish.details.name, changes);
            tx.audit().append(outlet, &entry).await?;
            Ok(self.menu_changed(here, tx, id.0).await?)
        })
        .await
    }

    pub async fn add_station(
        &self,
        here: &Here,
        actor: &Actor,
        name: &str,
    ) -> Result<(), AppError> {
        actor.must(Permission::ManageOutlet)?;
        let station = Station {
            id: StationId::generate(),
            name: Station::checked_name(name)?,
            archived_at: None,
            version: 1,
        };
        let tx = self.uow.begin().await?;
        tx.kitchen().insert_station(here.outlet.id, &station).await?;
        let action = AuditAction::StationAdded;
        let entry = here.entry(Some(actor), action, &station.name, Changes::none());
        tx.audit().append(here.outlet.id, &entry).await?;
        Ok(self.menu_changed(here, tx, station.id.0).await?)
    }

    pub async fn rename_station(
        &self,
        here: &Here,
        actor: &Actor,
        id: StationId,
        seen: i32,
        name: &str,
    ) -> Result<(), AppError> {
        actor.must(Permission::ManageOutlet)?;
        let name = Station::checked_name(name)?;
        let tx = self.uow.begin().await?;
        let old = find_station(tx.as_ref(), here, id).await?;
        let new = Station { name: name.clone(), version: seen, ..old.clone() };
        tx.kitchen().save_station(&new).await?;
        let changes = Changes::none().changed("name", &old.name, &name);
        let entry = here.entry(Some(actor), AuditAction::StationRenamed, &old.name, changes);
        tx.audit().append(here.outlet.id, &entry).await?;
        Ok(self.menu_changed(here, tx, id.0).await?)
    }

    /// Its dishes go back to the kitchen. Open tickets stay where they are.
    pub async fn remove_station(
        &self,
        here: &Here,
        actor: &Actor,
        id: StationId,
    ) -> Result<(), AppError> {
        actor.must(Permission::ManageOutlet)?;
        let tx = self.uow.begin().await?;
        let old = find_station(tx.as_ref(), here, id).await?;
        tx.kitchen().save_station(&Station { archived_at: Some(here.now), ..old.clone() }).await?;
        tx.menu().leave_station(here.outlet.id, id).await?;
        let action = AuditAction::StationRemoved;
        let entry = here.entry(Some(actor), action, &old.name, Changes::none());
        tx.audit().append(here.outlet.id, &entry).await?;
        Ok(self.menu_changed(here, tx, id.0).await?)
    }
}

fn target(round: &OrderRound) -> String {
    format!("#{} · {}", round.number, round.table_label)
}

async fn find_station(
    tx: &dyn crate::Transaction,
    here: &Here,
    id: StationId,
) -> Result<Station, AppError> {
    let stations = tx.kitchen().stations(here.outlet.id).await?;
    Ok(stations.into_iter().find(|station| station.id == id).ok_or(RepoError::NotFound)?)
}
