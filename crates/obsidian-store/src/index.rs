//! Index notes: `ODoc Home` links to one page per category, which links to its
//! notes. This is what gives Obsidian's graph its shape.

use crate::writer::write_file;
use agent_core::note::{Note, NoteKind};
use std::path::Path;

pub const HOME: &str = "ODoc Home";
const MARKER: &str = "odoc: index";

pub async fn write(dir: &Path, notes: &[Note]) -> anyhow::Result<()> {
    let mut home = String::from("# ODoc Home\n\n");
    for kind in NoteKind::ALL {
        let of_kind: Vec<&Note> = notes.iter().filter(|n| n.kind == kind).collect();
        home.push_str(&format!("- [[{}]] ({})\n", kind.folder(), of_kind.len()));

        let mut page = format!("# {}\n\n[[{HOME}]]\n\n", kind.folder());
        for note in of_kind {
            let times = if note.occurrences > 1 { format!(" (seen {} times)", note.occurrences) } else { String::new() };
            page.push_str(&format!("- [[{}]]{times}\n", note.title));
        }
        write_generated(&dir.join(format!("{}.md", kind.folder())), &page).await?;
    }
    write_generated(&dir.join(format!("{HOME}.md")), &home).await
}

/// Replaces only pages this app generated, never one the user wrote.
async fn write_generated(path: &Path, body: &str) -> anyhow::Result<()> {
    if let Ok(current) = tokio::fs::read_to_string(path).await {
        if !current.starts_with(&format!("---\n{MARKER}\n")) {
            return Ok(());
        }
    }
    write_file(path, &format!("---\n{MARKER}\n---\n\n{body}")).await
}
