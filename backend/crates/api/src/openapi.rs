use utoipa::OpenApi;

use crate::{error, health, sse, staging};

#[derive(OpenApi)]
#[openapi(
    info(
        title = "Kopi & Hearth POS API",
        description = "Generated from the Rust handlers. Do not edit."
    ),
    paths(health::live, health::ready, staging::stream, staging::ping),
    components(schemas(error::ErrorBody, sse::StreamHello, sse::StreamEvent))
)]
struct ApiDoc;

pub fn json() -> Result<String, serde_json::Error> {
    ApiDoc::openapi().to_pretty_json()
}
