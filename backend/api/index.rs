//! Vercel entry point. Keep it thin: everything lives in `crates/api`, so the
//! same router also runs under `crates/server`.

use tower::ServiceBuilder;
use vercel_runtime::{Error, axum::VercelLayer};

#[tokio::main]
async fn main() -> Result<(), Error> {
    api::telemetry::init();
    let state = api::AppState::from_env().await?;
    let app = ServiceBuilder::new().layer(VercelLayer::new()).service(api::router(state));
    vercel_runtime::run(app).await
}
