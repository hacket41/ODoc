//! The hosted services ODoc knows how to reach.

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Protocol {
    /// `/chat/completions`, which most services copy from OpenAI.
    OpenAi,
    /// `/messages`
    Anthropic,
}

#[derive(Debug, PartialEq, Eq)]
pub struct Provider {
    /// Name in the settings file. Never change one.
    pub id: &'static str,
    pub name: &'static str,
    /// Empty for the one whose address the user gives.
    pub url: &'static str,
    pub protocol: Protocol,
    /// Environment variable that can hold the key.
    pub key_env: &'static str,
    pub key_page: &'static str,
    /// What to know before choosing it.
    pub about: &'static str,
    /// Part of the name of a good first model, so nobody starts on the
    /// dearest one by accident.
    prefer: &'static str,
}

pub const CUSTOM: &str = "custom";

pub const PROVIDERS: [Provider; 6] = [
    Provider {
        id: "gemini",
        name: "Google Gemini",
        url: "https://generativelanguage.googleapis.com/v1beta/openai",
        protocol: Protocol::OpenAi,
        key_env: "GEMINI_API_KEY",
        key_page: "aistudio.google.com/apikey",
        about: "Has a free tier. On the free tier Google uses what you send to improve its products.",
        prefer: "flash",
    },
    Provider {
        id: "groq",
        name: "Groq",
        url: "https://api.groq.com/openai/v1",
        protocol: Protocol::OpenAi,
        key_env: "GROQ_API_KEY",
        key_page: "console.groq.com/keys",
        about: "Has a free plan with rate limits.",
        prefer: "gpt-oss-120b",
    },
    Provider {
        id: "openrouter",
        name: "OpenRouter",
        url: "https://openrouter.ai/api/v1",
        protocol: Protocol::OpenAi,
        key_env: "OPENROUTER_API_KEY",
        key_page: "openrouter.ai/settings/keys",
        about: "Many models with one key. Those ending in :free cost nothing, within a daily limit.",
        prefer: ":free",
    },
    Provider {
        id: "anthropic",
        name: "Anthropic Claude",
        url: "https://api.anthropic.com/v1",
        protocol: Protocol::Anthropic,
        key_env: "ANTHROPIC_API_KEY",
        key_page: "platform.claude.com/settings/keys",
        about: "Paid by use. Haiku models are the cheapest.",
        prefer: "haiku",
    },
    Provider {
        id: "openai",
        name: "OpenAI",
        url: "https://api.openai.com/v1",
        protocol: Protocol::OpenAi,
        key_env: "OPENAI_API_KEY",
        key_page: "platform.openai.com/api-keys",
        about: "Paid by use. Mini models are cheaper.",
        prefer: "mini",
    },
    Provider {
        id: CUSTOM,
        name: "Other (OpenAI-compatible)",
        url: "",
        protocol: Protocol::OpenAi,
        key_env: "ODOC_API_KEY",
        key_page: "",
        about: "Any server with an OpenAI-style API, such as LM Studio, vLLM or a company gateway.",
        prefer: "",
    },
];

pub fn find(id: &str) -> Option<&'static Provider> {
    PROVIDERS.iter().find(|p| p.id == id)
}

impl Provider {
    /// The model to start with when none was chosen.
    pub fn first_model(&self, models: &[String]) -> Option<String> {
        // Sorted by name, so the last match is usually the newest.
        let fits = |m: &&String| m.contains(self.prefer) && !m.contains("preview");
        models.iter().rev().find(fits).or(models.first()).cloned()
    }
}

/// Services list models of every kind; only some can hold a conversation.
pub(crate) fn can_chat(id: &str) -> bool {
    const OTHER: [&str; 17] = [
        "embed", "tts", "whisper", "transcribe", "image", "audio", "moderation", "dall-e", "realtime", "-live", "veo-",
        "imagen", "lyria", "sora", "orpheus", "guard", "robotics",
    ];
    let id = id.to_lowercase();
    !OTHER.iter().any(|w| id.contains(w))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn starts_on_a_cheap_model() {
        let models = |list: &[&str]| list.iter().map(|m| m.to_string()).collect::<Vec<_>>();
        let first = |id: &str, list: &[&str]| find(id).unwrap().first_model(&models(list)).unwrap();
        assert_eq!(first("anthropic", &["claude-haiku-4-5", "claude-haiku-5-5", "claude-opus-5-5"]), "claude-haiku-5-5");
        assert_eq!(first("openrouter", &["a/dear", "b/cheap:free", "c/dear"]), "b/cheap:free");
        assert_eq!(first("groq", &["something-new"]), "something-new");
        assert!(find("gemini").unwrap().first_model(&[]).is_none());
    }

    #[test]
    fn leaves_out_models_that_cannot_chat() {
        assert!(can_chat("gemini-3.8-flash") && can_chat("openai/gpt-oss-120b"));
        assert!(!can_chat("text-embedding-3-small") && !can_chat("whisper-large-v3"));
    }
}
