use crate::note::Note;
use async_trait::async_trait;
use tokio::sync::mpsc::UnboundedSender;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Role {
    System,
    User,
    Assistant,
}

impl Role {
    pub fn as_str(self) -> &'static str {
        match self {
            Role::System => "system",
            Role::User => "user",
            Role::Assistant => "assistant",
        }
    }
}

#[derive(Debug, Clone)]
pub struct ChatMessage {
    pub role: Role,
    pub content: String,
}

impl ChatMessage {
    pub fn new(role: Role, content: impl Into<String>) -> Self {
        Self { role, content: content.into() }
    }
}

#[derive(Debug, Clone)]
pub struct CompletionRequest {
    pub model: String,
    pub messages: Vec<ChatMessage>,
    pub temperature: f32,
    /// JSON schema the reply has to follow, if any.
    pub schema: Option<serde_json::Value>,
}

#[async_trait]
pub trait LlmClient: Send + Sync {
    async fn complete(&self, req: CompletionRequest) -> anyhow::Result<String>;
    /// Sends the reply to `out` piece by piece and returns the whole of it.
    async fn stream(&self, req: CompletionRequest, out: UnboundedSender<String>) -> anyhow::Result<String>;
    async fn list_models(&self) -> anyhow::Result<Vec<String>>;
}

#[async_trait]
pub trait NoteStore: Send + Sync {
    async fn load_notes(&self) -> anyhow::Result<Vec<Note>>;
    /// Writes the note and returns where it went, relative to the store, with
    /// `/` between folders.
    async fn write_note(&self, note: &Note) -> anyhow::Result<String>;
    /// Rebuilds whatever the store derives from its notes (indexes, mind map).
    async fn refresh_index(&self) -> anyhow::Result<()>;
}
