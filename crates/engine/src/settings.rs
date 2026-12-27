//! The settings file. The desktop app and the command line use the same one.

use crate::keys;
use crate::provider::{built_in, Provider, CUSTOM, GEMINI, OLLAMA};
use agent_core::agent::Agent;
use agent_core::ports::LlmClient;
use anyhow::Context;
use obsidian_store::vault::VaultStore;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;

#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub vault_path: Option<PathBuf>,
    pub project_path: Option<PathBuf>,
    /// Provider in use; none means the first one.
    pub provider: Option<String>,
    /// Chosen model of each provider.
    #[serde(alias = "hosted_models")]
    pub models: BTreeMap<String, String>,
    /// Addresses the user gave, by provider.
    pub addresses: BTreeMap<String, String>,
    /// Providers the user added by hand.
    pub providers: Vec<Provider>,
    pub theme: Option<String>,
    pub font: Option<String>,
    pub code_font: Option<String>,
    /// In pixels.
    pub text_size: Option<u32>,

    // Fields of older versions, moved by `migrate`.
    #[doc(hidden)]
    #[serde(skip_serializing)]
    pub model: Option<String>,
    #[doc(hidden)]
    #[serde(skip_serializing)]
    pub ollama_url: Option<String>,
    #[doc(hidden)]
    #[serde(skip_serializing)]
    pub custom_url: Option<String>,
}

pub fn config_dir() -> PathBuf {
    dirs::config_dir().unwrap_or_else(|| PathBuf::from(".")).join("obsidian-agent")
}

pub fn config_path() -> PathBuf {
    config_dir().join("config.json")
}

impl Settings {
    /// The saved settings, or the defaults when there are none that can be read.
    pub fn load() -> Self {
        Self::load_from(&config_path()).unwrap_or_default()
    }

    /// Changes the saved settings. They are read again first, so the desktop
    /// app and the command line don't undo each other's changes.
    pub fn update(change: impl FnOnce(&mut Self)) -> anyhow::Result<Self> {
        Self::update_at(&config_path(), change)
    }

    fn load_from(path: &Path) -> anyhow::Result<Self> {
        let text = match std::fs::read_to_string(path) {
            Ok(text) => text,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Self::default()),
            Err(e) => return Err(e).with_context(|| format!("can't read {}", path.display())),
        };
        let mut settings: Self = serde_json::from_str(&text).with_context(|| format!("{} has a mistake in it", path.display()))?;
        settings.migrate();
        Ok(settings)
    }

    fn update_at(path: &Path, change: impl FnOnce(&mut Self)) -> anyhow::Result<Self> {
        let mut settings = Self::load_from(path)?;
        change(&mut settings);
        keys::write_private(path, &serde_json::to_string_pretty(&settings)?)?;
        Ok(settings)
    }

    fn migrate(&mut self) {
        // No provider used to mean Ollama. Someone who uses a local model must
        // not be moved to a hosted one.
        if self.provider.is_none() && (self.model.is_some() || self.ollama_url.is_some()) {
            self.provider = Some(OLLAMA.into());
        }
        let moved = [
            (&mut self.models, OLLAMA, self.model.take()),
            (&mut self.addresses, OLLAMA, self.ollama_url.take()),
        ];
        for (map, id, value) in moved {
            if let Some(value) = value {
                map.entry(id.into()).or_insert(value);
            }
        }
        if let Some(url) = self.custom_url.take() {
            self.addresses.entry(CUSTOM.into()).or_insert(url);
        }
    }

    /// Every provider to choose from: the built-in ones, then the user's.
    pub fn all_providers(&self) -> Vec<Provider> {
        let mut all = built_in();
        for p in self.providers.iter().filter(|p| !p.id.is_empty()) {
            let mut p = p.clone();
            if p.name.is_empty() {
                p.name = p.id.clone();
            }
            if p.about.is_empty() {
                p.about = format!("Added in the settings file, at {}.", p.url);
            }
            match all.iter_mut().find(|known| known.id == p.id) {
                Some(known) => *known = p,
                None => all.push(p),
            }
        }
        all
    }

    pub fn find_provider(&self, id: &str) -> Option<Provider> {
        self.all_providers().into_iter().find(|p| p.id == id)
    }

    pub fn provider(&self) -> Provider {
        let id = self.provider.as_deref().unwrap_or(GEMINI);
        self.find_provider(id).unwrap_or_else(|| built_in().remove(0))
    }

    pub fn address(&self, provider: &Provider) -> String {
        let own = self.addresses.get(&provider.id).filter(|_| provider.own_address);
        own.cloned().unwrap_or_else(|| provider.url.clone())
    }

    /// The saved key, or else the one in the environment.
    pub fn api_key(&self, provider: &Provider) -> String {
        let env = || Some(&provider.key_env).filter(|e| !e.is_empty()).and_then(|e| std::env::var(e).ok());
        keys::load().remove(&provider.id).or_else(env).unwrap_or_default()
    }

    pub fn model(&self) -> Option<String> {
        self.models.get(&self.provider().id).cloned()
    }

    pub fn set_model(&mut self, model: Option<String>) {
        let id = self.provider().id;
        match model {
            Some(model) => drop(self.models.insert(id, model)),
            None => drop(self.models.remove(&id)),
        }
    }

    /// The model to use given what the provider offers now.
    pub fn fitting_model(&self, offered: &[String]) -> Option<String> {
        self.model().filter(|m| offered.contains(m)).or_else(|| self.provider().first_model(offered))
    }

    pub fn connect(&self) -> anyhow::Result<Arc<dyn LlmClient>> {
        let provider = self.provider();
        provider.connect(&self.address(&provider), &self.api_key(&provider))
    }

    /// The agent for these settings, or what is missing to have one.
    pub fn agent(&self) -> anyhow::Result<Agent> {
        let vault = self.vault_path.clone().context("choose a vault folder first")?;
        let model = self.model().with_context(|| format!("no model is chosen for {}", self.provider().name))?;
        Ok(Agent::new(self.connect()?, Arc::new(VaultStore::new(vault)), model))
    }

    pub fn is_light(&self) -> bool {
        self.theme.as_deref() == Some("light")
    }
}

/// Turns what someone types into a path field into a full path.
pub fn parse_path(text: &str) -> anyhow::Result<PathBuf> {
    let text = text.trim();
    let path = match text.strip_prefix('~') {
        Some(rest) if rest.is_empty() || rest.starts_with('/') => {
            dirs::home_dir().context("can't find your home folder")?.join(rest.trim_start_matches('/'))
        }
        _ => PathBuf::from(text),
    };
    anyhow::ensure!(path.is_absolute(), "use a full path, such as ~/Documents/ODoc");
    Ok(path)
}

/// Folder in the home folder where a new vault goes unless the user says otherwise.
pub const VAULT_FOLDER: &str = "ODocVault";

/// Where a new vault goes unless the user says otherwise: `~/ODocVault`.
pub fn suggested_vault() -> PathBuf {
    dirs::home_dir().unwrap_or_default().join(VAULT_FOLDER)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn read(json: &str) -> Settings {
        let tmp = tempfile::tempdir().unwrap();
        let path = tmp.path().join("config.json");
        std::fs::write(&path, json).unwrap();
        Settings::load_from(&path).unwrap()
    }

    #[test]
    fn new_users_start_with_gemini_and_local_users_stay_local() {
        assert_eq!(Settings::default().provider().id, GEMINI);
        let old = read(r#"{"model":"qwen3:4b","ollama_url":"http://box:1","theme":"dark"}"#);
        assert_eq!((old.provider().id.as_str(), old.model().as_deref()), (OLLAMA, Some("qwen3:4b")));
        assert_eq!(old.address(&old.provider()), "http://box:1");
        let hosted = read(r#"{"provider":"custom","custom_url":"https://x/v1","hosted_models":{"custom":"m"},"model":"q"}"#);
        assert_eq!((hosted.model().as_deref(), hosted.address(&hosted.provider()).as_str()), (Some("m"), "https://x/v1"));
    }

    #[test]
    fn a_new_vault_goes_in_the_home_folder() {
        let home = dirs::home_dir().unwrap();
        assert_eq!(suggested_vault(), home.join("ODocVault"));
        assert_eq!(parse_path("~/ODocVault").unwrap(), suggested_vault());
    }

    #[test]
    fn a_provider_can_be_added_by_hand() {
        let s = read(r#"{"provider":"lab","providers":[{"id":"lab","url":"http://10.0.0.5:8000/v1"},{"id":"claude-proxy","protocol":"anthropic","needs_key":true}]}"#);
        let lab = s.provider();
        assert_eq!((lab.name.as_str(), lab.protocol, lab.needs_key), ("lab", crate::Protocol::OpenAi, false));
        assert!(s.connect().is_ok());
        assert_eq!(s.find_provider("claude-proxy").unwrap().protocol, crate::Protocol::Anthropic);
    }

    #[test]
    fn updates_keep_what_the_other_program_saved() {
        let tmp = tempfile::tempdir().unwrap();
        let path = tmp.path().join("config.json");
        Settings::update_at(&path, |s| s.theme = Some("light".into())).unwrap();
        let both = Settings::update_at(&path, |s| s.set_model(Some("m".into()))).unwrap();
        assert!(both.is_light() && both.model().is_some());
        assert_eq!(Settings::load_from(&path).unwrap(), both);

        std::fs::write(&path, "{ broken").unwrap();
        assert!(Settings::update_at(&path, |_| ()).is_err());
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "{ broken", "a broken file is not replaced");
    }

    #[test]
    fn a_model_that_is_gone_is_replaced() {
        let mut s = Settings::default();
        s.set_model(Some("gemini-old".into()));
        let offered = ["gemini-helium".to_string(), "gemini-old".to_string()];
        assert_eq!(s.fitting_model(&offered).unwrap(), "gemini-old");
        assert_eq!(s.fitting_model(&offered[..1]).unwrap(), "gemini-helium");
    }
}
