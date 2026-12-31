//! Gemini and the weather service, played by a small local server.

use std::sync::{
    Arc,
    atomic::{AtomicUsize, Ordering},
};

use application::{AiModel, WeatherSource};
use axum::{
    Json, Router,
    http::{HeaderMap, StatusCode},
    routing::{get, post},
};
use domain::{Mood, ai_waiter::Proposal};
use infra::{gemini::Gemini, http, shared_store::MemoryStore, weather::OpenMeteo};
use serde_json::{Value, json};

async fn serve(router: Router) -> String {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    tokio::spawn(async move { axum::serve(listener, router).await });
    format!("http://{address}")
}

fn gemini(base: &str) -> Gemini {
    Gemini::at(http::client().unwrap(), base, "test-model".into(), "the-key".into())
}

#[tokio::test]
async fn gemini_answers_become_proposals() {
    let handler = |headers: HeaderMap, Json(body): Json<Value>| async move {
        assert_eq!(headers["x-goog-api-key"], "the-key");
        assert_eq!(body["systemInstruction"]["parts"][0]["text"], "Be kind");
        assert_eq!(body["contents"][0]["parts"][0]["text"], "two laksa");
        Json(json!({ "candidates": [{ "content": { "parts": [
            { "text": "Let me think about it", "thought": true },
            { "text": "Coming up!" },
            { "functionCall": { "name": "add_to_basket", "args": { "items": [
                { "dishCode": "D2", "quantity": 2, "note": "Less spicy" },
                { "quantity": 1 },
                "nonsense"
            ] } } },
            { "functionCall": { "name": "remove_from_basket", "args": { "items": [{ "dishCode": "D1" }] } } },
            { "functionCall": { "name": "suggest_dishes", "args": { "dishCodes": ["D3", 4] } } },
            { "functionCall": { "name": "send_order", "args": {} } }
        ] } }] }))
    };
    let base = serve(Router::new().route("/v1beta/models/{*rest}", post(handler))).await;
    let answer = gemini(&base).ask("Be kind", "two laksa").await.unwrap();
    assert_eq!(answer.text.trim(), "Coming up!");
    assert_eq!(
        answer.proposals,
        [
            Proposal::Add { code: "D2".into(), quantity: 2, note: "Less spicy".into() },
            Proposal::Remove { code: "D1".into(), quantity: None },
            Proposal::Suggest { codes: vec!["D3".into()] },
        ]
    );
}

#[tokio::test]
async fn gemini_errors_never_show_the_key() {
    let refuse = || async { (StatusCode::FORBIDDEN, "bad key the-key") };
    let base = serve(Router::new().route("/v1beta/models/{*rest}", post(refuse))).await;
    for address in [base.as_str(), "http://127.0.0.1:1"] {
        let error = gemini(address).ask("x", "y").await.unwrap_err().to_string();
        assert!(!error.contains("the-key"), "{error}");
    }
    let empty = || async { Json(json!({ "candidates": [{ "finishReason": "SAFETY" }] })) };
    let base = serve(Router::new().route("/v1beta/models/{*rest}", post(empty))).await;
    assert!(gemini(&base).ask("x", "y").await.is_err());
}

#[tokio::test]
async fn the_weather_is_fetched_once_for_everyone() {
    let calls = Arc::new(AtomicUsize::new(0));
    let counter = Arc::clone(&calls);
    let handler = move || {
        counter.fetch_add(1, Ordering::Relaxed);
        async {
            Json(json!({ "current": {
                "temperature_2m": 24.4, "relative_humidity_2m": 91, "weather_code": 63
            } }))
        }
    };
    let base = serve(Router::new().route("/v1/forecast", get(handler))).await;
    let source = OpenMeteo::at(http::client().unwrap(), Arc::new(MemoryStore::default()), &base);
    for _ in 0..3 {
        let weather = source.current(1.46, 110.43, "Kuching", 12).await.unwrap();
        assert_eq!((weather.temp_c, weather.mood, weather.is_live), (24, Mood::Rainy, true));
    }
    assert_eq!(calls.load(Ordering::Relaxed), 1);
}

#[tokio::test]
async fn a_failing_weather_service_gets_a_rest() {
    let calls = Arc::new(AtomicUsize::new(0));
    let counter = Arc::clone(&calls);
    let handler = move || {
        counter.fetch_add(1, Ordering::Relaxed);
        async { StatusCode::BAD_GATEWAY }
    };
    let base = serve(Router::new().route("/v1/forecast", get(handler))).await;
    let source = OpenMeteo::at(http::client().unwrap(), Arc::new(MemoryStore::default()), &base);
    for _ in 0..3 {
        assert!(source.current(1.46, 110.43, "Kuching", 12).await.is_err());
    }
    assert_eq!(calls.load(Ordering::Relaxed), 1);
}
