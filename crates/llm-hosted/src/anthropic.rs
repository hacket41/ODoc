use crate::dialect::{schema_in_words, Dialect, End};
use agent_core::ports::{CompletionRequest, Role};
use reqwest::RequestBuilder;
use serde_json::{json, Value};

const VERSION: &str = "2026-10-21";
/// Anthropic wants a limit. It covers hidden thinking as well as the answer.
const MAX_TOKENS: u32 = 16_000;

/// Anthropic's `/messages`.
pub struct Anthropic;

impl Dialect for Anthropic {
    fn chat_path(&self) -> &'static str {
        "messages"
    }

    fn models_path(&self) -> &'static str {
        "models?limit=1000"
    }

    fn prepare(&self, request: RequestBuilder) -> RequestBuilder {
        request.header("anthropic-version", VERSION)
    }

    fn body(&self, req: &CompletionRequest, stream: bool, enforce_schema: bool) -> Value {
        let (system, turns): (Vec<_>, Vec<_>) = req.messages.iter().partition(|m| m.role == Role::System);
        let mut system: Vec<String> = system.iter().map(|m| m.content.clone()).collect();
        let messages: Vec<Value> =
            turns.iter().map(|m| json!({"role": m.role.as_str(), "content": m.content})).collect();
        let mut body = json!({"model": req.model, "messages": messages, "stream": stream, "max_tokens": MAX_TOKENS});
        if let Some(schema) = &req.schema {
            if enforce_schema {
                body["output_config"] = json!({"format": {"type": "json_schema", "schema": schema}});
            } else {
                system.push(schema_in_words(schema));
            }
        }
        if !system.is_empty() {
            body["system"] = json!(system.join("\n\n"));
        }
        body
    }

    fn read(&self, reply: &Value) -> (String, End) {
        let blocks = reply["content"].as_array().map(Vec::as_slice).unwrap_or_default();
        let text = blocks.iter().filter(|b| b["type"] == "text").filter_map(|b| b["text"].as_str()).collect();
        (text, End::of(&reply["stop_reason"]))
    }

    fn read_event(&self, event: &Value) -> (String, End) {
        let delta = &event["delta"];
        let text = if delta["type"] == "text_delta" { delta["text"].as_str() } else { None };
        (text.unwrap_or_default().into(), End::of(&delta["stop_reason"]))
    }
}
