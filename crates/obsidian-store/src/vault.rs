use crate::{canvas, index, layout, writer};
use agent_core::note::{Note, NoteKind};
use agent_core::ports::NoteStore;
use agent_core::training;
use anyhow::Context;
use async_trait::async_trait;
use serde_json::json;
use std::collections::HashSet;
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
    /// nothing that exists is replaced. Notes in an earlier layout are moved
    /// into the one `layout` describes.
    pub async fn init(&self) -> anyhow::Result<()> {
        anyhow::ensure!(self.dir.is_absolute(), "use a full path, such as /home/you/Vault");
        anyhow::ensure!(!self.dir.is_file(), "{} is a file, not a folder", self.dir.display());
        tokio::fs::create_dir_all(&self.dir)
            .await
            .with_context(|| format!("can't create {}", self.dir.display()))?;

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
        self.move_earlier_notes().await?;
        self.refresh_index().await
    }

    /// Moves notes from where earlier versions put them, `<category>/<title>.md`
    /// and then `<project>/<session>/<category>/<title>.md`, to the folders
    /// `layout` describes. A note somewhere else was put there by the user and
    /// stays. Only the place changes, never the text, and nothing that is
    /// already there is replaced. A flat note goes with the summary it links
    /// to; one without goes by its date.
    async fn move_earlier_notes(&self) -> anyhow::Result<usize> {
        let notes = self.load_notes().await?;
        let flat = |n: &Note| n.file.as_deref() == Some(&format!("{}/{}.md", n.kind.folder(), n.title));
        let summaries: HashSet<&str> =
            notes.iter().filter(|n| n.kind == NoteKind::Summary).map(|n| n.title.as_str()).collect();
        let mut moved = 0;
        for note in &notes {
            let mut placed = Note { file: None, ..note.clone() };
            if let Some((project, session)) = layout::earlier_place(note) {
                placed.project = project;
                placed.session = placed.session.or(Some(session));
            } else if !flat(note) {
                continue;
            } else if placed.session.is_none() {
                placed.session = match note.kind {
                    NoteKind::Summary => Some(note.title.clone()),
                    _ => note.links.iter().find(|l| summaries.contains(l.as_str())).cloned(),
                };
            }
            let from = self.dir.join(note.file.as_deref().unwrap_or_default());
            let to = writer::note_path(&self.dir, &placed);
            if to.exists() {
                continue;
            }
            if let Some(parent) = to.parent() {
                tokio::fs::create_dir_all(parent).await?;
            }
            tokio::fs::rename(&from, &to)
                .await
                .with_context(|| format!("can't move {} to {}", from.display(), to.display()))?;
            moved += 1;
            // Folders left empty go; one with anything else in it stays.
            let mut folder = from.parent();
            while let Some(dir) = folder.filter(|d| *d != self.dir) {
                if tokio::fs::remove_dir(dir).await.is_err() {
                    break;
                }
                folder = dir.parent();
            }
        }
        Ok(moved)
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
        for (path, kind) in layout::note_files(&self.dir).await? {
            let Some(stem) = path.file_stem().and_then(|s| s.to_str()) else { continue };
            let text = tokio::fs::read_to_string(&path)
                .await
                .with_context(|| format!("can't read {}", path.display()))?;
            let mut note = Note::from_markdown(stem, kind, &text);
            let relative = path.strip_prefix(&self.dir).unwrap_or(&path);
            note.file = Some(relative.iter().map(|p| p.to_string_lossy()).collect::<Vec<_>>().join("/"));
            notes.push(note);
        }
        notes.sort_by(|a, b| b.created.cmp(&a.created).then_with(|| a.title.cmp(&b.title)));
        Ok(notes)
    }

    async fn write_note(&self, note: &Note) -> anyhow::Result<String> {
        let path = writer::note_path(&self.dir, note);
        writer::write_file(&path, &note.to_markdown())
            .await
            .with_context(|| format!("can't write {}", path.display()))?;
        Ok(layout::file(note))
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
        let mut note = Note::new(NoteKind::Error, "Off by one", "## Fix\nUse ..=");
        note.project = Some("todo-demo".into());
        note.session = Some("2026-12-24 Fixed the todo list".into());
        let file = "Projects/todo-demo/2026-12/2026-12-24 Fixed the todo list/Coding Errors/Off by one.md";
        assert_eq!(store.write_note(&note).await.unwrap(), file);
        store.refresh_index().await.unwrap();

        assert!(tmp.path().join(file).is_file());
        let loaded = store.load_notes().await.unwrap();
        assert_eq!(loaded, [Note { file: Some(file.into()), ..note }]);
        let index = std::fs::read_to_string(tmp.path().join("Coding Errors.md")).unwrap();
        assert!(index.contains("- [[Off by one]]"));
        let canvas = std::fs::read_to_string(tmp.path().join(canvas::FILE)).unwrap();
        assert!(canvas.contains(file));
        assert_eq!(store.export_training().await.unwrap().1, 1);

        // A note seen again is written where it already is.
        let mut again = loaded[0].clone();
        again.occurrences = 2;
        assert_eq!(store.write_note(&again).await.unwrap(), file);
        assert_eq!(store.load_notes().await.unwrap(), [again]);
    }

    #[tokio::test]
    async fn notes_in_the_old_flat_layout_are_moved_as_they_are() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path();
        let write = |path: &str, text: &str| {
            std::fs::create_dir_all(dir.join(path).parent().unwrap()).unwrap();
            std::fs::write(dir.join(path), text).unwrap();
        };
        let summary = "---\ntype: final-summary\nproject: todo-demo\ncreated: 2026-12-24\n---\n\nFixed it.\n";
        let error = "---\ntype: coding-error\ncreated: 2026-12-24\n---\n\nMy own words.\n\n## Related\n\n- [[2026-12-24 Fixed it]]\n";
        write("Final Summaries/2026-12-24 Fixed it.md", summary);
        write("Coding Errors/Off by one.md", error);
        write("Things Learned/Alone.md", "---\ncreated: 2026-11-02\n---\n\nText\n");
        let kept = "---\ncreated: 2026-12-24\n---\n\nold\n";
        write("Coding Patterns/Kept.md", kept);
        write("Projects/General/2026-12/2026-12-24/Coding Patterns/Kept.md", "already there");
        write("Training/Coding Errors/Not a note.md", "x");

        let store = VaultStore::new(dir);
        store.init().await.unwrap();
        let read = |path: &str| std::fs::read_to_string(dir.join(path)).unwrap();
        let session = "2026-12/2026-12-24 Fixed it";
        assert_eq!(read(&format!("Projects/todo-demo/{session}/Final Summaries/2026-12-24 Fixed it.md")), summary);
        assert_eq!(read(&format!("Projects/General/{session}/Coding Errors/Off by one.md")), error);
        assert_eq!(read("Projects/General/2026-11/2026-11-02/Things Learned/Alone.md"), "---\ncreated: 2026-11-02\n---\n\nText\n");
        assert_eq!(read("Coding Patterns/Kept.md"), kept, "nothing is replaced");
        assert_eq!(read("Projects/General/2026-12/2026-12-24/Coding Patterns/Kept.md"), "already there");
        assert!(!dir.join("Coding Errors").exists() && dir.join("Coding Patterns").exists());

        let notes = store.load_notes().await.unwrap();
        assert_eq!(notes.len(), 5, "{notes:?}");
        assert!(notes.iter().all(|n| !n.title.contains("Not a note")));
    }

    #[tokio::test]
    async fn notes_in_project_folders_move_under_projects_and_months() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path();
        let write = |path: &str, text: &str| {
            std::fs::create_dir_all(dir.join(path).parent().unwrap()).unwrap();
            std::fs::write(dir.join(path), text).unwrap();
        };
        // Written before notes kept their session.
        let note = "---\ntype: coding-error\nproject: todo-demo\ncreated: 2026-12-24\n---\n\nMine.\n";
        write("todo-demo/2026-12-24 Fixed it/Coding Errors/Off by one.md", note);
        // Moved there by the user: it does not match where ODoc put it.
        write("todo-demo/Keep/Coding Errors/Mine.md", note);

        VaultStore::new(dir).init().await.unwrap();
        let moved = "Projects/todo-demo/2026-12/2026-12-24 Fixed it/Coding Errors/Off by one.md";
        assert_eq!(std::fs::read_to_string(dir.join(moved)).unwrap(), note);
        assert!(!dir.join("todo-demo/2026-12-24 Fixed it").exists(), "the empty session folder goes");
        assert!(dir.join("todo-demo/Keep/Coding Errors/Mine.md").is_file());
    }

    #[tokio::test]
    async fn refuses_relative_paths() {
        assert!(VaultStore::new("vault").init().await.is_err());
    }
}
