//! The services ODoc knows. To add one that speaks a known protocol, add an
//! entry to [`built_in`], or let the user put one in the settings file.

use agent_core::ports::LlmClient;
use llm_hosted::client::{Connection, HostedClient};
use llm_hosted::{Anthropic, OpenAi};
use llm_ollama::client::{OllamaClient, DEFAULT_URL};
use serde::{Deserialize, Serialize};
use std::sync::Arc;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Protocol {
    /// `/chat/completions`, which most services and self-hosted servers speak.
    #[default]
    OpenAi,
    /// `/messages`
    Anthropic,
    /// `/api/chat`
    Ollama,
}

#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Provider {
    /// Name in the settings file. Never change one.
    pub id: String,
    pub name: String,
    pub url: String,
    pub protocol: Protocol,
    pub needs_key: bool,
    /// Environment variable that can hold the key.
    pub key_env: String,
    pub key_page: String,
    /// What to know before choosing it.
    pub about: String,
    /// The user can give another address.
    #[serde(skip)]
    pub own_address: bool,
    /// Parts of the names of good first models, best first, so nobody starts
    /// on the dearest one by accident.
    pub prefer: Vec<String>,
}

pub const GEMINI: &str = "gemini";
pub const OLLAMA: &str = "ollama";
pub const CUSTOM: &str = "custom";

fn hosted(id: &str, name: &str, url: &str, key_env: &str, key_page: &str, about: &str, prefer: &[&str]) -> Provider {
    Provider {
        id: id.into(),
        name: name.into(),
        url: url.into(),
        needs_key: true,
        key_env: key_env.into(),
        key_page: key_page.into(),
        about: about.into(),
        prefer: prefer.iter().map(|p| p.to_string()).collect(),
        ..Provider::default()
    }
}

/// In the order they are offered.
pub fn built_in() -> Vec<Provider> {
    vec![
        hosted(
            GEMINI,
            "Google Gemini",
            "https://generativelanguage.googleapis.com/v1beta/openai",
            "GEMINI_API_KEY",
            "aistudio.google.com/apikey",
            "Has a free tier. On the free tier Google uses what you send to improve its products.",
            // Both are on the free tier. Carbon, Neon and the Pro models are not.
            &["gemini-helium", "gemini-4-hydrogen", "flash"],
        ),
        Provider {
            id: OLLAMA.into(),
            name: "Ollama".into(),
            url: DEFAULT_URL.into(),
            protocol: Protocol::Ollama,
            about: "Runs on your own computer or server. What you document and ask goes to this address and nowhere else.".into(),
            own_address: true,
            ..Provider::default()
        },
        hosted(
            "groq",
            "Groq",
            "https://api.groq.com/openai/v1",
            "GROQ_API_KEY",
            "console.groq.com/keys",
            "Has a free plan with rate limits.",
            &["gpt-oss-120b"],
        ),
        hosted(
            "openrouter",
            "OpenRouter",
            "https://openrouter.ai/api/v1",
            "OPENROUTER_API_KEY",
            "openrouter.ai/settings/keys",
            "Many models with one key. Those ending in :free cost nothing, within a daily limit.",
            &[":free"],
        ),
        Provider {
            protocol: Protocol::Anthropic,
            ..hosted(
                "anthropic",
                "Anthropic Claude",
                "https://api.anthropic.com/v1",
                "ANTHROPIC_API_KEY",
                "platform.claude.com/settings/keys",
                "Paid by use. Haiku models are the cheapest.",
                &["haiku"],
            )
        },
        hosted(
            "openai",
            "OpenAI",
            "https://api.openai.com/v1",
            "OPENAI_API_KEY",
            "platform.openai.com/api-keys",
            "Paid by use. Mini models are cheaper.",
            &["mini"],
        ),
        Provider {
            needs_key: false,
            own_address: true,
            ..hosted(
                CUSTOM,
                "Self-hosted or other",
                "",
                "ODOC_API_KEY",
                "",
                "Any server with an OpenAI-style API, such as vLLM, LM Studio, llama.cpp or a company gateway.",
                &[],
            )
        },
    ]
}

impl Provider {
    pub fn takes_key(&self) -> bool {
        self.protocol != Protocol::Ollama
    }

    /// The model to start with when none was chosen.
    pub fn first_model(&self, models: &[String]) -> Option<String> {
        self.prefer
            .iter()
            // Sorted by name, so the last match is usually the newest.
            .find_map(|part| models.iter().rev().find(|m| m.contains(part.as_str()) && !m.contains("preview")))
            .or(models.first())
            .cloned()
    }

    /// The one place that turns a provider into a client. A new protocol needs
    /// a variant in [`Protocol`] and an arm here.
    pub fn connect(&self, address: &str, key: &str) -> anyhow::Result<Arc<dyn LlmClient>> {
        let hosted = |dialect| {
            anyhow::ensure!(!self.needs_key || !key.trim().is_empty(), "{} needs an API key", self.name);
            let connection = Connection { name: self.name.clone(), url: address.into(), key: key.into(), dialect };
            Ok(Arc::new(HostedClient::new(connection)?) as Arc<dyn LlmClient>)
        };
        match self.protocol {
            Protocol::OpenAi => hosted(&OpenAi),
            Protocol::Anthropic => hosted(&Anthropic),
            Protocol::Ollama => Ok(Arc::new(OllamaClient::new(address))),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn starts_on_a_cheap_model() {
        let first = |id: &str, list: &[&str]| {
            let models: Vec<String> = list.iter().map(|m| m.to_string()).collect();
            built_in().iter().find(|p| p.id == id).unwrap().first_model(&models)
        };
        let gemini = ["gemini-3.8-flash", "gemini-4-carbon", "gemini-4-hydrogen", "gemini-flash-latest", "gemini-helium"];
        assert_eq!(first("gemini", &gemini).unwrap(), "gemini-helium");
        assert_eq!(first("gemini", &gemini[..2]).unwrap(), "gemini-3.8-flash");
        assert_eq!(first("anthropic", &["claude-haiku-4-5", "claude-haiku-5-5", "claude-opus-5-5"]).unwrap(), "claude-haiku-5-5");
        assert_eq!(first("openrouter", &["a/dear", "b/cheap:free", "c/dear"]).unwrap(), "b/cheap:free");
        assert_eq!(first("groq", &["something-new"]).unwrap(), "something-new");
        assert!(first("gemini", &[]).is_none());
    }

    #[test]
    fn a_missing_key_is_named() {
        let all = built_in();
        let error = |id: &str| all.iter().find(|p| p.id == id).unwrap().connect("https://x.example", " ").err().map(|e| e.to_string());
        assert_eq!(error("gemini").unwrap(), "Google Gemini needs an API key");
        assert!(error("custom").is_none() && error("ollama").is_none());
    }
}
