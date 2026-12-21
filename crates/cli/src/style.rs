//! Colours. Only the terminal's own sixteen, so they fit any theme.

use agent_core::note::NoteKind;
use std::io::IsTerminal;
use std::sync::OnceLock;

/// Follows no-color.org, and leaves files and pipes plain.
pub fn colors() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| {
        let refused = std::env::var_os("NO_COLOR").is_some_and(|v| !v.is_empty()) || std::env::var_os("TERM").is_some_and(|t| t == "dumb");
        !refused && std::io::stdout().is_terminal()
    })
}

pub fn paint(code: &str, text: &str) -> String {
    if colors() && !text.is_empty() {
        format!("\x1b[{code}m{text}\x1b[0m")
    } else {
        text.to_string()
    }
}

pub fn dim(text: &str) -> String {
    paint("2", text)
}

pub fn bold(text: &str) -> String {
    paint("1", text)
}

pub fn red(text: &str) -> String {
    paint("31", text)
}

pub fn kind(kind: NoteKind, text: &str) -> String {
    let code = match kind {
        NoteKind::Pattern => "32",
        NoteKind::Error => "31",
        NoteKind::Lesson => "33",
        NoteKind::Summary => "36",
    };
    paint(code, text)
}

/// One word for a category, where the folder name is too long.
pub fn kind_name(kind: NoteKind) -> &'static str {
    match kind {
        NoteKind::Pattern => "pattern",
        NoteKind::Error => "error",
        NoteKind::Lesson => "lesson",
        NoteKind::Summary => "summary",
    }
}
