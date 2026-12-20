use crate::{canvas, index, writer};
use agent_core::note::{Note, NoteKind};
use agent_core::ports::NoteStore;
use agent_core::training;
use anyhow::Context;
use async_trait::async_trait;
use serde_json::json;
use std::path::{Path, PathBuf};

pub struct VaultStore {
    dir: PathBuf,
}

impl VaultStore {
    pub fn new(dir: impl Into<PathBuf>) -> Self {
        Self { dir: dir.into() }
    }

    pub fn dir(&self) -> &Path {
        &self.dir
    }

    /// Makes the folder an Obsidian vault. Safe on a vault already in use:
    /// nothing that exists is replaced.
    pub async fn init(&self) -> anyhow::Result<()> {
        anyhow::ensure!(self.dir.is_absolute(), "use a full path, such as /home/you/Vault");
        anyhow::ensure!(!self.dir.is_file(), "{} is a file, not a folder", self.dir.display());
        for kind in NoteKind::ALL {
            let folder = self.dir.join(kind.folder());
            tokio::fs::create_dir_all(&folder)
                .await
                .with_context(|| format!("can't create {}", folder.display()))?;
        }

        let settings = self.dir.join(".obsidian");
        if !settings.exists() {
            let groups: Vec<_> = NoteKind::ALL
                .iter()
                .map(|k| {
                    let rgb = u32::from_str_radix(&k.color()[1..], 16).unwrap_or_default();
                    json!({"query": format!("path:\"{}\"", k.folder()), "color": {"a": 1, "rgb": rgb}})
                })
                .collect();
            let graph = json!({"colorGroups": groups, "showArrow": false, "showTags": false});
            writer::write_file(&settings.join("app.json"), "{}\n").await?;
            writer::write_file(&settings.join("graph.json"), &serde_json::to_string_pretty(&graph)?).await?;
        }
        self.refresh_index().await
    }

    /// Writes the fine-tuning dataset and returns where it is and how many
    /// examples it has.
    pub async fn export_training(&self) -> anyhow::Result<(PathBuf, usize)> {
        let data = training::to_jsonl(&self.load_notes().await?);
        let path = self.dir.join("Training").join("odoc-dataset.jsonl");
        writer::write_file(&path, &data).await?;
        Ok((path, data.lines().count()))
    }
}

#[async_trait]
impl NoteStore for VaultStore {
    async fn load_notes(&self) -> anyhow::Result<Vec<Note>> {
        let mut notes = vec![];
        for kind in NoteKind::ALL {
            let Ok(mut entries) = tokio::fs::read_dir(self.dir.join(kind.folder())).await else { continue };
            while let Some(entry) = entries.next_entry().await? {
                let path = entry.path();
                let Some(stem) = path.file_stem().and_then(|s| s.to_str()) else { continue };
                if path.extension().is_none_or(|e| e != "md") || stem.starts_with('.') {
                    continue;
                }
                let text = tokio::fs::read_to_string(&path)
                    .await
                    .with_context(|| format!("can't read {}", path.display()))?;
                notes.push(Note::from_markdown(stem, kind, &text));
            }
        }
        notes.sort_by(|a, b| b.created.cmp(&a.created).then_with(|| a.title.cmp(&b.title)));
        Ok(notes)
    }

    async fn write_note(&self, note: &Note) -> anyhow::Result<()> {
        let path = writer::note_path(&self.dir, note);
        writer::write_file(&path, &note.to_markdown())
            .await
            .with_context(|| format!("can't write {}", path.display()))
    }

    async fn refresh_index(&self) -> anyhow::Result<()> {
        let notes = self.load_notes().await?;
        index::write(&self.dir, &notes).await?;
        canvas::write(&self.dir, &notes).await
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn init_keeps_an_existing_vault_intact() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path();
        std::fs::create_dir(dir.join(".obsidian")).unwrap();
        std::fs::write(dir.join(".obsidian/app.json"), "mine").unwrap();
        std::fs::write(dir.join("Coding Errors.md"), "my own page").unwrap();

        let store = VaultStore::new(dir);
        store.init().await.unwrap();
        assert_eq!(std::fs::read_to_string(dir.join(".obsidian/app.json")).unwrap(), "mine");
        assert!(!dir.join(".obsidian/graph.json").exists());
        assert_eq!(std::fs::read_to_string(dir.join("Coding Errors.md")).unwrap(), "my own page");
        assert!(dir.join("ODoc Home.md").exists());
    }

    #[tokio::test]
    async fn notes_are_stored_indexed_and_exported() {
        let tmp = tempfile::tempdir().unwrap();
        let store = VaultStore::new(tmp.path());
        store.init().await.unwrap();
        let note = Note::new(NoteKind::Error, "Off by one", "## Fix\nUse ..=");
        store.write_note(&note).await.unwrap();
        store.refresh_index().await.unwrap();
        assert_eq!(store.load_notes().await.unwrap(), [note]);
        let index = std::fs::read_to_string(tmp.path().join("Coding Errors.md")).unwrap();
        assert!(index.contains("- [[Off by one]]"));
        assert_eq!(store.export_training().await.unwrap().1, 1);
    }

    #[tokio::test]
    async fn refuses_relative_paths() {
        assert!(VaultStore::new("vault").init().await.is_err());
    }
}
