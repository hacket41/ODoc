//! Where notes live in the vault:
//! `Projects/<project>/<month>/<session>/<category>/<title>.md`. The session
//! folder is named after its summary, which starts with the date, and the
//! month folder after that date, as in
//! `Projects/todo-demo/2026-12/2026-12-24 Fix todo load/Coding Errors/Off-by-one in done.md`.
//! Work from no project, such as pasted text or a chat, goes under `General`.
//! The vault's top level holds only `Projects`, ODoc's index pages and the mind map.

use agent_core::note::{clean_title, Note, NoteKind};
use std::path::{Path, PathBuf};

pub const PROJECTS: &str = "Projects";
pub const NO_PROJECT: &str = "General";
const UNDATED: &str = "Undated";

/// Folders that hold no notes.
const SKIP: &[&str] = &["Training"];

fn project(note: &Note) -> String {
    note.project.as_deref().map(clean_title).unwrap_or_else(|| NO_PROJECT.into())
}

fn session(note: &Note) -> String {
    match (&note.session, note.created.trim()) {
        (Some(session), _) => clean_title(session),
        (None, "") => UNDATED.into(),
        (None, created) => clean_title(created),
    }
}

/// `2026-12` for a session folder that starts with `2026-12-24`.
fn month(session: &str) -> String {
    let dated = session.get(..10).is_some_and(|d| {
        d.char_indices().all(|(i, c)| if matches!(i, 4 | 7) { c == '-' } else { c.is_ascii_digit() })
    });
    if dated { session[..7].to_string() } else { UNDATED.into() }
}

/// The folder of a project, or of work from none, relative to the vault.
pub fn project_folder(project: Option<&str>) -> PathBuf {
    PathBuf::from(PROJECTS).join(project.map(clean_title).unwrap_or_else(|| NO_PROJECT.into()))
}

/// The month folder that sessions of a project begun on `date`, such as
/// `2026-12-24`, go in.
pub fn month_folder(project: Option<&str>, date: &str) -> PathBuf {
    project_folder(project).join(month(date))
}

/// The folder a new note goes in, relative to the vault.
pub fn folder(note: &Note) -> PathBuf {
    let session = session(note);
    let path = month_folder(note.project.as_deref(), &session);
    if session == UNDATED { path } else { path.join(session) }.join(note.kind.folder())
}

/// The project and session of a note where versions before the `Projects`
/// folder put it: `<project>/<session>/<category>/<title>.md`, with the
/// session dated and the project the note's own. None for any other place.
pub fn earlier_place(note: &Note) -> Option<(Option<String>, String)> {
    let file = note.file.as_deref()?;
    let parts: Vec<&str> = file.split('/').collect();
    let [project_dir, session_dir, category, name] = parts[..] else { return None };
    let fits = category == note.kind.folder()
        && name.strip_suffix(".md") == Some(note.title.as_str())
        && project_dir == project(note)
        && project_dir != PROJECTS
        && (month(session_dir) != UNDATED || session_dir == UNDATED);
    fits.then(|| (note.project.clone(), session_dir.to_string()))
}

fn joined(path: &Path) -> String {
    path.iter().map(|p| p.to_string_lossy()).collect::<Vec<_>>().join("/")
}

/// The note's file relative to the vault, with `/` between folders: where it
/// already is, or else where a new note goes.
pub fn file(note: &Note) -> String {
    note.file.clone().unwrap_or_else(|| joined(&folder(note).join(format!("{}.md", note.title))))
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
    fn a_project_and_a_date_name_the_month_folder() {
        assert_eq!(month_folder(Some("todo-demo"), "2026-12-24"), Path::new("Projects/todo-demo/2026-12"));
        assert_eq!(month_folder(None, "2026-12-24"), Path::new("Projects/General/2026-12"));
        assert_eq!(month_folder(Some("todo-demo"), ""), Path::new("Projects/todo-demo/Undated"));
        let mut note = Note::new(NoteKind::Error, "Off by one", "x");
        (note.project, note.session) = (Some("todo-demo".into()), Some("2026-12-24 Fix it".into()));
        assert!(folder(&note).starts_with(month_folder(Some("todo-demo"), "2026-12-24")));
    }

    #[test]
    fn the_earlier_layout_is_known_by_its_shape() {
        let mut note = Note::new(NoteKind::Error, "Off by one", "x");
        note.project = Some("todo-demo".into());
        let at = |note: &mut Note, file: &str| {
            note.file = Some(file.into());
            earlier_place(note)
        };
        let session = "2026-12-24 Fix todo".to_string();
        assert_eq!(at(&mut note, "todo-demo/2026-12-24 Fix todo/Coding Errors/Off by one.md"), Some((note.project.clone(), session)));
        assert_eq!(at(&mut note, "todo-demo/Mine/Coding Errors/Off by one.md"), None, "not dated");
        assert_eq!(at(&mut note, "other/2026-12-24/Coding Errors/Off by one.md"), None, "another project");
        assert_eq!(at(&mut note, "Projects/todo-demo/2026-12/Coding Errors/Off by one.md"), None);
        note.project = None;
        assert!(at(&mut note, "General/2026-12-24/Coding Errors/Off by one.md").is_some());
    }

    #[test]
    fn notes_go_under_project_session_and_category() {
        let mut note = Note::new(NoteKind::Error, "Off by one", "x");
        note.created = "2026-12-24".into();
        assert_eq!(file(&note), "Projects/General/2026-12/2026-12-24/Coding Errors/Off by one.md");

        note.project = Some("todo-demo".into());
        note.session = Some("2026-12-24 Fix todo: load/save".into());
        assert_eq!(file(&note), "Projects/todo-demo/2026-12/2026-12-24 Fix todo load save/Coding Errors/Off by one.md");

        note.session = Some("Work with no date".into());
        assert_eq!(file(&note), "Projects/todo-demo/Undated/Work with no date/Coding Errors/Off by one.md");
        note.session = None;
        note.created = String::new();
        assert_eq!(file(&note), "Projects/todo-demo/Undated/Coding Errors/Off by one.md");

        note.file = Some("Mine/Coding Errors/Off by one.md".into());
        assert_eq!(file(&note), "Mine/Coding Errors/Off by one.md", "a note stays where it is");
    }
}
