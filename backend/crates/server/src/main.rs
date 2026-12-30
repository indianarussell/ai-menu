//! The same API as an ordinary program: local work, load tests, and a way off
//! Vercel if its Rust runtime causes trouble.

use std::{env, error::Error, process::ExitCode};

#[tokio::main]
async fn main() -> ExitCode {
    match serve().await {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("Could not run the server: {error}");
            ExitCode::FAILURE
        }
    }
}

async fn serve() -> Result<(), Box<dyn Error>> {
    // A missing .env is fine; real variables win over the file.
    dotenvy::dotenv().ok();
    api::telemetry::init();

    let host = env::var("HOST").unwrap_or_else(|_| "127.0.0.1".into());
    let port: u16 = env::var("PORT").map_or(Ok(3001), |p| p.parse())?;
    let state = api::AppState::from_env().await?;
    let listener = tokio::net::TcpListener::bind((host.as_str(), port)).await?;
    tracing::info!("listening on http://{}", listener.local_addr()?);

    // Open live streams would hold up a graceful stop, so Ctrl+C just stops.
    tokio::select! {
        result = async { axum::serve(listener, api::router(state)).await } => result?,
        _ = tokio::signal::ctrl_c() => tracing::info!("stopping"),
    }
    Ok(())
}
