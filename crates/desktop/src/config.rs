use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::io::Write;
use std::path::{Path, PathBuf};

pub const APP_ID: &str = "dev.obsidianagent.app";

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct AppConfig {
    pub vault_path: Option<PathBuf>,
    pub font: Option<String>,
    pub theme: Option<String>,
    pub ollama_url: Option<String>,
    /// Model for Ollama.
    pub model: Option<String>,
    /// Hosted provider in use; none means Ollama.
    pub provider: Option<String>,
    /// Chosen model of each hosted provider.
    pub hosted_models: BTreeMap<String, String>,
    /// Address of the provider that has none of its own.
    pub custom_url: Option<String>,
    pub project_path: Option<PathBuf>,
}

fn config_dir() -> PathBuf {
    dirs::config_dir().unwrap_or_else(|| PathBuf::from(".")).join("obsidian-agent")
}

fn config_path() -> PathBuf {
    config_dir().join("config.json")
}

/// API keys live apart from the settings, in a file only the user can read.
pub fn load_keys() -> BTreeMap<String, String> {
    std::fs::read_to_string(config_dir().join("keys.json"))
        .ok()
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or_default()
}

pub fn save_key(provider: &str, key: &str) -> anyhow::Result<()> {
    save_key_in(&config_dir(), load_keys(), provider, key)
}

fn save_key_in(dir: &Path, mut keys: BTreeMap<String, String>, provider: &str, key: &str) -> anyhow::Result<()> {
    if key.is_empty() {
        keys.remove(provider);
    } else {
        keys.insert(provider.into(), key.into());
    }
    std::fs::create_dir_all(dir)?;
    // Written aside first, so the keys are never readable or half written.
    let (path, new) = (dir.join("keys.json"), dir.join("keys.json.new"));
    let _ = std::fs::remove_file(&new);
    let mut options = std::fs::OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600);
    options.open(&new)?.write_all(serde_json::to_string_pretty(&keys)?.as_bytes())?;
    std::fs::rename(new, path)?;
    Ok(())
}

impl AppConfig {
    pub fn load() -> Self {
        let path = config_path();
        std::fs::read_to_string(&path)
            .ok()
            .and_then(|s| serde_json::from_str(&s).ok())
            .unwrap_or_default()
    }

    pub fn save(&self) -> anyhow::Result<()> {
        let path = config_path();
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        std::fs::write(path, serde_json::to_string_pretty(self)?)?;
        Ok(())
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
            let home = dirs::home_dir().ok_or_else(|| anyhow::anyhow!("can't find your home folder"))?;
            home.join(rest.trim_start_matches('/'))
        }
        _ => PathBuf::from(text),
    };
    anyhow::ensure!(path.is_absolute(), "use a full path, such as ~/Documents/ODoc");
    Ok(path)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn old_settings_still_load() {
        let config: AppConfig = serde_json::from_str(r#"{"model":"qwen3:4b","theme":"dark"}"#).unwrap();
        assert_eq!(config.model.as_deref(), Some("qwen3:4b"));
        assert!(config.provider.is_none());
    }

    #[cfg(unix)]
    #[test]
    fn keys_are_private_and_can_be_removed() {
        use std::os::unix::fs::PermissionsExt;
        let dir = std::env::temp_dir().join(format!("odoc-keys-{}", std::process::id()));
        let file = dir.join("keys.json");
        save_key_in(&dir, BTreeMap::new(), "groq", "k").unwrap();
        assert_eq!(std::fs::metadata(&file).unwrap().permissions().mode() & 0o777, 0o600);
        assert!(std::fs::read_to_string(&file).unwrap().contains("groq"));
        save_key_in(&dir, BTreeMap::from([("groq".into(), "k".into())]), "groq", "").unwrap();
        assert_eq!(std::fs::read_to_string(&file).unwrap(), "{}");
        std::fs::remove_dir_all(dir).unwrap();
    }
}
