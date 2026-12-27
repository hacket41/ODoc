//! Where notes live in the vault:
//! `<project>/<session>/<category>/<title>.md`, where the session folder is
//! named after its summary, which starts with the date, as in
//! `todo-demo/2026-12-24 Fix todo load/Coding Errors/Off-by-one in done.md`.
//! Work from no project, such as pasted text or a chat, goes under `General`.

use agent_core::note::{clean_title, Note, NoteKind};
use std::path::{Path, PathBuf};

pub const NO_PROJECT: &str = "General";

/// Folders that hold no notes.
const SKIP: &[&str] = &["Training"];

/// The folder a new note goes in, relative to the vault.
pub fn folder(note: &Note) -> PathBuf {
    let project = note.project.as_deref().map(clean_title).unwrap_or_else(|| NO_PROJECT.into());
    let session = match (&note.session, note.created.trim()) {
        (Some(session), _) => clean_title(session),
        (None, "") => "Undated".into(),
        (None, created) => clean_title(created),
    };
    PathBuf::from(project).join(session).join(note.kind.folder())
}

/// The note's file relative to the vault, with `/` between folders: where it
/// already is, or else where a new note goes.
pub fn file(note: &Note) -> String {
    note.file.clone().unwrap_or_else(|| {
        let path = folder(note).join(format!("{}.md", note.title));
        path.iter().map(|p| p.to_string_lossy()).collect::<Vec<_>>().join("/")
    })
}

/// Every note file in the vault, at any depth: a `.md` file whose folder is
/// named after a category. Hidden folders, such as `.obsidian`, are skipped.
pub async fn note_files(vault: &Path) -> anyhow::Result<Vec<(PathBuf, NoteKind)>> {
    let mut found = vec![];
    let mut folders = vec![vault.to_path_buf()];
    while let Some(dir) = folders.pop() {
        let Ok(mut entries) = tokio::fs::read_dir(&dir).await else { continue };
        let kind = NoteKind::ALL.into_iter().find(|k| dir != vault && dir.file_name().is_some_and(|n| n == k.folder()));
        while let Some(entry) = entries.next_entry().await? {
            let path = entry.path();
            let name = entry.file_name().to_string_lossy().into_owned();
            if name.starts_with('.') {
                continue;
            }
            let kind_of_entry = entry.file_type().await?;
            if kind_of_entry.is_dir() {
                if !(dir == vault && SKIP.contains(&name.as_str())) {
                    folders.push(path);
                }
            } else if let Some(kind) = kind.filter(|_| kind_of_entry.is_file() && name.ends_with(".md")) {
                found.push((path, kind));
            }
        }
    }
    found.sort_by(|a, b| a.0.cmp(&b.0));
    Ok(found)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn notes_go_under_project_session_and_category() {
        let mut note = Note::new(NoteKind::Error, "Off by one", "x");
        note.created = "2026-12-24".into();
        assert_eq!(file(&note), "General/2026-12-24/Coding Errors/Off by one.md");

        note.project = Some("todo-demo".into());
        note.session = Some("2026-12-24 Fix todo: load/save".into());
        assert_eq!(file(&note), "todo-demo/2026-12-24 Fix todo load save/Coding Errors/Off by one.md");

        note.file = Some("Mine/Coding Errors/Off by one.md".into());
        assert_eq!(file(&note), "Mine/Coding Errors/Off by one.md", "a note stays where it is");
    }
}
