use crate::ports::{ChatMessage, Role};

/// The current conversation. Long-term memory is the vault itself, see `recall`.
#[derive(Debug, Clone, Default)]
pub struct WorkingMemory {
    pub turns: Vec<ChatMessage>,
}

impl WorkingMemory {
    pub fn push(&mut self, role: Role, content: impl Into<String>) {
        self.turns.push(ChatMessage { role, content: content.into() });
    }

    pub fn as_transcript(&self) -> String {
        self.turns
            .iter()
            .map(|t| format!("{}: {}", t.role.as_str(), t.content))
            .collect::<Vec<_>>()
            .join("\n\n")
    }
}
