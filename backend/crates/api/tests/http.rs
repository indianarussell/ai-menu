use std::time::Duration;

use api::{AppState, router};
use axum::{
    Router,
    body::{Body, BodyDataStream},
    http::{Request, StatusCode},
    response::Response,
};
use futures::StreamExt;
use infra::{Config, Database};
use tower::ServiceExt;

struct App {
    router: Router,
    _folder: TempFolder,
}

struct TempFolder(std::path::PathBuf);

impl Drop for TempFolder {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

async fn app(extra: &[(&str, &str)], migrate: bool) -> App {
    let folder = std::env::temp_dir().join(format!("api_{}", uuid::Uuid::now_v7().simple()));
    std::fs::create_dir_all(&folder).unwrap();
    let url = format!("sqlite://{}/test.db?mode=rwc", folder.display());
    let config = Config::from_lookup(|name| {
        if name == "DATABASE_URL" {
            return Some(url.clone());
        }
        extra.iter().find(|(k, _)| *k == name).map(|(_, v)| (*v).to_owned())
    })
    .unwrap();
    if migrate {
        Database::connect(&config).await.unwrap().migrate_up().await.unwrap();
    }
    let state = AppState::new(config).await.unwrap();
    App { router: router(state), _folder: TempFolder(folder) }
}

async fn call(app: &App, method: &str, path: &str) -> Response {
    let request = Request::builder().method(method).uri(path).body(Body::empty()).unwrap();
    app.router.clone().oneshot(request).await.unwrap()
}

async fn json(response: Response) -> serde_json::Value {
    let bytes = axum::body::to_bytes(response.into_body(), 1 << 20).await.unwrap();
    serde_json::from_slice(&bytes).unwrap()
}

async fn next_chunk(stream: &mut BodyDataStream) -> Option<String> {
    let chunk = tokio::time::timeout(Duration::from_secs(5), stream.next()).await.unwrap()?;
    Some(String::from_utf8(chunk.unwrap().to_vec()).unwrap())
}

const PROBES: (&str, &str) = ("STAGING_PROBES", "on");

#[tokio::test]
async fn ready_reports_each_dependency() {
    let app = app(&[], true).await;
    let response = call(&app, "GET", "/api/health/ready").await;
    assert_eq!(response.status(), StatusCode::OK);
    assert_eq!(response.headers()["x-sql-statements"], "1");
    let body = json(response).await;
    assert_eq!(body["database"]["kind"], "sqlite");
    assert_eq!(body["eventBus"]["connected"], true);
    assert_eq!(body["outletConfigured"], false);
}

#[tokio::test]
async fn a_database_without_tables_is_not_ready() {
    let app = app(&[], false).await;
    let response = call(&app, "GET", "/api/health/ready").await;
    assert_eq!(response.status(), StatusCode::SERVICE_UNAVAILABLE);
    assert_eq!(json(response).await["database"]["connected"], false);
    assert_eq!(call(&app, "GET", "/api/health/live").await.status(), StatusCode::OK);
}

#[tokio::test]
async fn a_ping_reaches_an_open_stream() {
    let app = app(&[PROBES], true).await;
    let response = call(&app, "GET", "/api/staging/stream").await;
    assert_eq!(response.headers()["content-type"], "text/event-stream");
    let mut stream = response.into_body().into_data_stream();
    let hello = next_chunk(&mut stream).await.unwrap();
    assert!(hello.contains("event: hello") && hello.contains("retry: 1000"), "{hello}");

    let ping = json(call(&app, "POST", "/api/staging/ping").await).await;
    let update = next_chunk(&mut stream).await.unwrap();
    assert!(update.contains("event: update"), "{update}");
    assert!(update.contains(ping["eventId"].as_str().unwrap()), "{update}");
}

#[tokio::test]
async fn a_stream_says_bye_and_ends_by_itself() {
    let app = app(&[PROBES, ("SSE_MAX_SECONDS", "1")], true).await;
    let mut stream = call(&app, "GET", "/api/staging/stream").await.into_body().into_data_stream();
    assert!(next_chunk(&mut stream).await.unwrap().contains("event: hello"));
    assert!(next_chunk(&mut stream).await.unwrap().contains("event: bye"));
    assert!(next_chunk(&mut stream).await.is_none());
}

#[tokio::test]
async fn probes_are_off_unless_asked_for() {
    let app = app(&[], true).await;
    for (method, path) in [("GET", "/api/staging/stream"), ("POST", "/api/staging/ping")] {
        let response = call(&app, method, path).await;
        assert_eq!(response.status(), StatusCode::NOT_FOUND);
        assert_eq!(json(response).await["code"], "not_found");
    }
}

#[tokio::test]
async fn a_ping_is_saved_even_when_redis_is_down() {
    // Port 1 refuses connections.
    let app =
        app(&[PROBES, ("EVENT_BUS", "redis"), ("REDIS_URL", "redis://127.0.0.1:1")], true).await;
    assert_eq!(call(&app, "POST", "/api/staging/ping").await.status(), StatusCode::ACCEPTED);
    let stream = call(&app, "GET", "/api/staging/stream").await;
    assert_eq!(stream.status(), StatusCode::SERVICE_UNAVAILABLE);
    assert_eq!(json(stream).await["code"], "live_updates_down");
}
