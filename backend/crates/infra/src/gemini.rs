use application::{AiAnswer, AiError, AiModel};
use async_trait::async_trait;
use domain::ai_waiter::Proposal;
use serde::Deserialize;
use serde_json::{Value, json};

/// Google's Gemini. Its words stop at this file: callers see `Proposal`.
pub struct Gemini {
    http: reqwest::Client,
    base_url: String,
    model: String,
    key: String,
}

impl Gemini {
    pub fn new(http: reqwest::Client, model: String, key: String) -> Self {
        Self::at(http, "https://generativelanguage.googleapis.com", model, key)
    }

    /// Another address, for tests.
    pub fn at(http: reqwest::Client, base_url: &str, model: String, key: String) -> Self {
        Self { http, base_url: base_url.into(), model, key }
    }
}

#[derive(Deserialize)]
struct Answer {
    #[serde(default)]
    candidates: Vec<Candidate>,
}

#[derive(Deserialize)]
struct Candidate {
    content: Option<Content>,
}

#[derive(Deserialize)]
struct Content {
    #[serde(default)]
    parts: Vec<Part>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Part {
    text: Option<String>,
    /// Marks the model's private reasoning, which diners must not see.
    #[serde(default)]
    thought: bool,
    function_call: Option<Call>,
}

#[derive(Deserialize)]
struct Call {
    name: String,
    #[serde(default)]
    args: Value,
}

#[async_trait]
impl AiModel for Gemini {
    async fn ask(&self, instructions: &str, message: &str) -> Result<AiAnswer, AiError> {
        let url = format!("{}/v1beta/models/{}:generateContent", self.base_url, self.model);
        let body = json!({
            "systemInstruction": { "parts": [{ "text": instructions }] },
            "contents": [{ "role": "user", "parts": [{ "text": message }] }],
            "tools": [{ "functionDeclarations": tools() }],
            "generationConfig": { "temperature": 0.65, "maxOutputTokens": 420 },
        });
        let response = self
            .http
            .post(url)
            .header("x-goog-api-key", &self.key)
            .json(&body)
            .send()
            .await
            // Without the URL, in case it ever carries something private.
            .map_err(|e| AiError(e.without_url().to_string()))?;
        if !response.status().is_success() {
            return Err(AiError(format!("HTTP {}", response.status().as_u16())));
        }
        let answer: Answer =
            response.json().await.map_err(|e| AiError(e.without_url().to_string()))?;
        let content = answer.candidates.into_iter().next().and_then(|c| c.content);
        let parts = content.map(|c| c.parts).unwrap_or_default();
        if parts.is_empty() {
            return Err(AiError("empty answer".into()));
        }
        let mut result = AiAnswer::default();
        for part in parts.into_iter().filter(|p| !p.thought) {
            if let Some(text) = part.text {
                result.text.push_str(text.trim());
                result.text.push(' ');
            }
            if let Some(call) = part.function_call {
                result.proposals.extend(proposals(&call));
            }
        }
        Ok(result)
    }
}

/// Reads only what we expect. Anything else is dropped.
fn proposals(call: &Call) -> Vec<Proposal> {
    let items = || call.args["items"].as_array().into_iter().flatten();
    let code = |item: &Value| item["dishCode"].as_str().map(str::to_owned);
    match call.name.as_str() {
        "add_to_basket" => items()
            .filter_map(|item| {
                Some(Proposal::Add {
                    code: code(item)?,
                    quantity: item["quantity"].as_i64().unwrap_or(1),
                    note: item["note"].as_str().unwrap_or_default().to_owned(),
                })
            })
            .collect(),
        "remove_from_basket" => items()
            .filter_map(|item| {
                Some(Proposal::Remove { code: code(item)?, quantity: item["quantity"].as_i64() })
            })
            .collect(),
        "suggest_dishes" => {
            let codes = call.args["dishCodes"].as_array().into_iter().flatten();
            vec![Proposal::Suggest {
                codes: codes.filter_map(Value::as_str).map(str::to_owned).collect(),
            }]
        }
        _ => vec![],
    }
}

fn tools() -> Value {
    let code = json!({ "type": "STRING", "description": "Dish code from the menu, such as D3" });
    json!([
        {
            "name": "add_to_basket",
            "description": "Put dishes that are in stock into the diner's basket.",
            "parameters": { "type": "OBJECT", "required": ["items"], "properties": { "items": {
                "type": "ARRAY",
                "items": { "type": "OBJECT", "required": ["dishCode", "quantity"], "properties": {
                    "dishCode": code,
                    "quantity": { "type": "INTEGER", "description": "1 to 20" },
                    "note": { "type": "STRING", "description": "Short kitchen note, such as Less spicy" }
                }}
            }}}
        },
        {
            "name": "remove_from_basket",
            "description": "Take dishes out of the diner's basket, or fewer of them.",
            "parameters": { "type": "OBJECT", "required": ["items"], "properties": { "items": {
                "type": "ARRAY",
                "items": { "type": "OBJECT", "required": ["dishCode"], "properties": {
                    "dishCode": code,
                    "quantity": { "type": "INTEGER", "description": "Leave out to remove them all" }
                }}
            }}}
        },
        {
            "name": "suggest_dishes",
            "description": "Show up to 3 dish cards without adding anything.",
            "parameters": { "type": "OBJECT", "required": ["dishCodes"], "properties": {
                "dishCodes": { "type": "ARRAY", "items": { "type": "STRING" } }
            }}
        }
    ])
}
