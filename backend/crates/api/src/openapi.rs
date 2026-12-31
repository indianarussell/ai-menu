use utoipa::OpenApi;

use crate::{
    audit, error, events, guests, health, menu, outlet, rounds, sse, staff, staging, tables, waiter,
};

#[derive(OpenApi)]
#[openapi(
    info(
        title = "Kopi & Hearth POS API",
        description = "Generated from the Rust handlers. Do not edit."
    ),
    paths(
        health::live,
        health::ready,
        outlet::show,
        outlet::weather,
        outlet::settings,
        outlet::save_settings,
        menu::show,
        menu::add,
        menu::edit,
        menu::archive,
        menu::availability,
        menu::add_category,
        menu::rename_category,
        menu::photo_targets,
        guests::join,
        guests::seat,
        guests::nickname,
        guests::basket,
        guests::set_line,
        guests::remove_line,
        guests::remove_sold_out,
        guests::send,
        guests::orders,
        guests::ask_for,
        tables::floor,
        tables::set_state,
        tables::open,
        tables::party,
        tables::move_to,
        tables::merge,
        tables::split,
        tables::close,
        tables::order,
        tables::acknowledge,
        tables::add_zone,
        tables::rename_zone,
        tables::remove_zone,
        tables::add_tables,
        tables::edit_table,
        tables::remove_table,
        tables::new_key,
        rounds::board,
        rounds::edit,
        rounds::accept,
        rounds::start,
        rounds::ready,
        rounds::serve,
        rounds::cancel,
        waiter::ask,
        events::listen,
        staff::door,
        staff::register,
        staff::sign_in,
        staff::sign_out,
        staff::change_pin,
        staff::approve,
        staff::people,
        staff::add_person,
        staff::edit_person,
        staff::remove_person,
        staff::reset_pin,
        staff::devices,
        staff::device_code,
        staff::cancel_device,
        audit::page,
        staging::stream,
        staging::ping,
    ),
    components(schemas(error::ErrorBody, sse::StreamHello, sse::StreamEvent))
)]
struct ApiDoc;

pub fn json() -> Result<String, serde_json::Error> {
    ApiDoc::openapi().to_pretty_json()
}
