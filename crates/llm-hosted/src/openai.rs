use crate::dialect::{schema_in_words, Dialect, End};
use agent_core::ports::CompletionRequest;
use serde_json::{json, Value};

/// `/chat/completions`, which most services copy from OpenAI.
pub struct OpenAi;

impl Dialect for OpenAi {
    fn chat_path(&self) -> &'static str {
        "chat/completions"
    }

    // `temperature` is left out: many hosted models refuse it.
    fn body(&self, req: &CompletionRequest, stream: bool, enforce_schema: bool) -> Value {
        let mut messages: Vec<Value> =
            req.messages.iter().map(|m| json!({"role": m.role.as_str(), "content": m.content})).collect();
        if let Some(schema) = req.schema.as_ref().filter(|_| !enforce_schema) {
            messages.insert(0, json!({"role": "system", "content": schema_in_words(schema)}));
        }
        let mut body = json!({"model": req.model, "messages": messages, "stream": stream});
        if let Some(schema) = req.schema.as_ref().filter(|_| enforce_schema) {
            body["response_format"] = json!({
                "type": "json_schema",
                "json_schema": {"name": "session", "strict": true, "schema": schema},
            });
        }
        body
    }

    fn read(&self, reply: &Value) -> (String, End) {
        let choice = &reply["choices"][0];
        (choice["message"]["content"].as_str().unwrap_or_default().into(), End::of(&choice["finish_reason"]))
    }

    fn read_event(&self, event: &Value) -> (String, End) {
        let choice = &event["choices"][0];
        (choice["delta"]["content"].as_str().unwrap_or_default().into(), End::of(&choice["finish_reason"]))
    }
}
