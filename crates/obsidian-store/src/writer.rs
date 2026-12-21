use agent_core::note::Note;
use std::path::{Path, PathBuf};

pub fn note_path(vault_dir: &Path, note: &Note) -> PathBuf {
    vault_dir.join(note.kind.folder()).join(format!("{}.md", note.title))
}

/// Writes next to the target and renames, so Obsidian never reads half a file.
pub async fn write_file(path: &Path, text: &str) -> anyhow::Result<()> {
    if let Some(parent) = path.parent() {
        tokio::fs::create_dir_all(parent).await?;
    }
    let name = path.file_name().unwrap_or_default().to_string_lossy();
    let temp = path.with_file_name(format!(".{name}.tmp"));
    tokio::fs::write(&temp, text).await?;
    tokio::fs::rename(&temp, path).await?;
    Ok(())
}
