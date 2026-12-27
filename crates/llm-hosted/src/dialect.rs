use agent_core::ports::CompletionRequest;
use reqwest::RequestBuilder;
use serde_json::Value;

/// Why a reply ended, as far as it matters here.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum End {
    Normal,
    OutOfRoom,
    Declined,
}

impl End {
    pub(crate) fn of(reason: &Value) -> Self {
        match reason.as_str() {
            Some("length" | "max_tokens" | "model_context_window_exceeded") => Self::OutOfRoom,
            Some("content_filter" | "refusal") => Self::Declined,
            _ => Self::Normal,
        }
    }
}

/// How one kind of API words its requests and replies. A service with a new
/// kind of API needs one of these and nothing else in this crate.
pub trait Dialect: Send + Sync {
    /// Path of the chat endpoint, after the base address.
    fn chat_path(&self) -> &'static str;

    /// Path of the list of models.
    fn models_path(&self) -> &'static str {
        "models"
    }

    /// Headers besides the key.
    fn prepare(&self, request: RequestBuilder) -> RequestBuilder {
        request
    }

    /// With `enforce_schema` off, a schema in `req` is asked for in words.
    fn body(&self, req: &CompletionRequest, stream: bool, enforce_schema: bool) -> Value;

    /// Text and ending of a whole reply.
    fn read(&self, reply: &Value) -> (String, End);

    /// The same for one event of a stream.
    fn read_event(&self, event: &Value) -> (String, End);
}

pub(crate) fn schema_in_words(schema: &Value) -> String {
    format!("Reply with one JSON object that follows this JSON schema, and nothing else:\n{schema}")
}
