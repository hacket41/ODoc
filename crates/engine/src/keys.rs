//! API keys live apart from the settings, in a file only the user can read.

use crate::settings::config_dir;
use std::collections::BTreeMap;
use std::io::Write;
use std::path::Path;

pub type Keys = BTreeMap<String, String>;

pub fn load() -> Keys {
    std::fs::read_to_string(config_dir().join("keys.json"))
        .ok()
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or_default()
}

/// Saves the key of a provider. An empty one removes it.
pub fn save(provider: &str, key: &str) -> anyhow::Result<()> {
    save_in(&config_dir(), load(), provider, key.trim())
}

fn save_in(dir: &Path, mut keys: Keys, provider: &str, key: &str) -> anyhow::Result<()> {
    if key.is_empty() {
        keys.remove(provider);
    } else {
        keys.insert(provider.into(), key.into());
    }
    write_private(&dir.join("keys.json"), &serde_json::to_string_pretty(&keys)?)
}

/// Written aside first, so the file is never readable by others or half written.
pub(crate) fn write_private(path: &Path, text: &str) -> anyhow::Result<()> {
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    let new = path.with_extension("json.new");
    let _ = std::fs::remove_file(&new);
    let mut options = std::fs::OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600);
    options.open(&new)?.write_all(text.as_bytes())?;
    std::fs::rename(new, path)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg(unix)]
    #[test]
    fn keys_are_private_and_can_be_removed() {
        use std::os::unix::fs::PermissionsExt;
        let tmp = tempfile::tempdir().unwrap();
        let file = tmp.path().join("keys.json");
        save_in(tmp.path(), Keys::new(), "groq", "k").unwrap();
        assert_eq!(std::fs::metadata(&file).unwrap().permissions().mode() & 0o777, 0o600);
        assert!(std::fs::read_to_string(&file).unwrap().contains("groq"));
        save_in(tmp.path(), Keys::from([("groq".into(), "k".into())]), "groq", "").unwrap();
        assert_eq!(std::fs::read_to_string(&file).unwrap(), "{}");
    }
}
