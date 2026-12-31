use utoipa::OpenApi;

use crate::{error, events, health, menu, outlet, rounds, sse, staff, staging, waiter};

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
        rounds::quote,
        rounds::send,
        rounds::mine,
        rounds::board,
        rounds::edit,
        rounds::accept,
        rounds::start,
        rounds::ready,
        rounds::serve,
        rounds::cancel,
        waiter::ask,
        waiter::added,
        events::listen,
        staff::sign_in,
        staging::stream,
        staging::ping,
    ),
    components(schemas(error::ErrorBody, sse::StreamHello, sse::StreamEvent))
)]
struct ApiDoc;

pub fn json() -> Result<String, serde_json::Error> {
    ApiDoc::openapi().to_pretty_json()
}
