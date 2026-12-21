//! The input line: history, completion and the list of commands below it.

use crate::commands::COMMANDS;
use crate::style::{bold, colors, dim};
use engine::settings::config_dir;
use reedline::{
    default_emacs_keybindings, ColumnarMenu, Completer, CompletionResult, EditCommand, Emacs, FileBackedHistory, KeyCode,
    KeyModifiers, MenuBuilder, Prompt, PromptEditMode, PromptHistorySearch, Reedline, ReedlineEvent, ReedlineMenu, Span,
    StatusLine, Suggestion,
};
use std::borrow::Cow;
use std::sync::{Arc, Mutex};

/// What the editor shows and completes, kept up to date by the session.
#[derive(Default)]
pub struct Shared {
    pub status: String,
    pub titles: Vec<String>,
}

pub fn build(shared: Arc<Mutex<Shared>>) -> anyhow::Result<Reedline> {
    let mut keys = default_emacs_keybindings();
    let tab = ReedlineEvent::UntilFound(vec![ReedlineEvent::Menu("complete".into()), ReedlineEvent::MenuNext]);
    keys.add_binding(KeyModifiers::NONE, KeyCode::Tab, tab);
    let newline = ReedlineEvent::Edit(vec![EditCommand::InsertNewline]);
    for modifier in [KeyModifiers::ALT, KeyModifiers::SHIFT] {
        keys.add_binding(modifier, KeyCode::Enter, newline.clone());
    }
    keys.add_binding(KeyModifiers::CONTROL, KeyCode::Char('j'), newline);

    let menu = ColumnarMenu::default().with_name("complete").with_columns(1).with_marker("> ");
    let mut editor = Reedline::create()
        .with_ansi_colors(colors())
        .with_edit_mode(Box::new(Emacs::new(keys)))
        .with_completer(Box::new(Complete(shared.clone())))
        .with_menu(ReedlineMenu::EngineCompleter(Box::new(menu)))
        .with_quick_completions(true)
        .with_partial_completions(true)
        .with_status_line(Box::new(Below(shared)))
        .use_bracketed_paste(true);
    if let Some(history) = history() {
        editor = editor.with_history(Box::new(history));
    }
    Ok(editor)
}

/// Questions can be private, so only the user can read the file.
fn history() -> Option<FileBackedHistory> {
    let path = config_dir().join("history.txt");
    std::fs::create_dir_all(config_dir()).ok()?;
    let mut options = std::fs::OpenOptions::new();
    options.create(true).append(true);
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600);
    options.open(&path).ok()?;
    FileBackedHistory::with_file(500, path).ok()
}

pub struct Mark;

impl Prompt for Mark {
    fn render_prompt_left(&self) -> Cow<'_, str> {
        "".into()
    }
    fn render_prompt_right(&self) -> Cow<'_, str> {
        "".into()
    }
    fn render_prompt_indicator(&self, _: PromptEditMode) -> Cow<'_, str> {
        "> ".into()
    }
    fn render_prompt_multiline_indicator(&self) -> Cow<'_, str> {
        "  ".into()
    }
    fn render_prompt_history_search_indicator(&self, search: PromptHistorySearch) -> Cow<'_, str> {
        format!("search {}: ", search.term).into()
    }
}

/// Commands that fit what is typed, or else the model and the vault.
struct Below(Arc<Mutex<Shared>>);

impl StatusLine for Below {
    fn status(&mut self, line: &str, _: usize, columns: u16, _: bool) -> String {
        if line.starts_with('/') && !line.contains(char::is_whitespace) {
            let fitting = COMMANDS.iter().filter(|c| c.name.starts_with(&line[1..]));
            let list: Vec<String> = fitting
                .map(|c| {
                    let name = format!("/{} {}", c.name, c.takes);
                    let room = usize::from(columns).saturating_sub(26);
                    format!("  {}{}", bold(&format!("{name:<22}")), dim(&c.about.chars().take(room).collect::<String>()))
                })
                .collect();
            if !list.is_empty() {
                return list.join("\n");
            }
            return dim("  There is no such command. /help lists them.");
        }
        let status: String = self.0.lock().map(|s| s.status.clone()).unwrap_or_default();
        dim(&format!("  {status}").chars().take(columns.into()).collect::<String>())
    }
}

struct Complete(Arc<Mutex<Shared>>);

impl Completer for Complete {
    fn complete(&mut self, line: &str, pos: usize) -> CompletionResult {
        let titles = self.0.lock().map(|s| s.titles.clone()).unwrap_or_default();
        let dir = std::env::current_dir().unwrap_or_default();
        let (start, found) = complete(&line[..pos], &titles, &dir);
        let found: Vec<Suggestion> = found
            .into_iter()
            .map(|value| Suggestion {
                // A folder goes on; anything else is finished.
                append_whitespace: !value.ends_with('/'),
                value,
                span: Span::new(start, pos),
                ..Suggestion::default()
            })
            .collect();
        CompletionResult::fresh(found)
    }
}

/// Where the completed part starts, and what it could become.
fn complete(line: &str, titles: &[String], dir: &std::path::Path) -> (usize, Vec<String>) {
    let word = line.rfind(char::is_whitespace).map_or(0, |i| i + line[i..].chars().next().map_or(1, char::len_utf8));
    if let Some(path) = line[word..].strip_prefix('@') {
        return (word + 1, tools::files::matching(path, dir));
    }
    let Some(command) = line.strip_prefix('/') else { return (word, vec![]) };
    match command.split_once(' ') {
        None => {
            let fits = COMMANDS.iter().filter(|c| c.name.starts_with(command));
            (0, fits.map(|c| format!("/{}", c.name)).collect())
        }
        Some(("open", typed)) => {
            let typed_low = typed.to_lowercase();
            let fits = titles.iter().filter(|t| t.to_lowercase().contains(&typed_low));
            (line.len() - typed.len(), fits.take(20).cloned().collect())
        }
        Some(("document" | "project" | "vault", _)) => (word, tools::files::matching(&line[word..], dir)),
        _ => (word, vec![]),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn completes_commands_titles_and_files() {
        let tmp = std::env::temp_dir();
        let titles = ["Mutex held across await".to_string(), "Off by one".to_string()];
        assert_eq!(complete("/mod", &titles, &tmp), (0, vec!["/model".into()]));
        assert_eq!(complete("/open mutex he", &titles, &tmp), (6, vec![titles[0].clone()]));
        assert!(complete("plain text", &titles, &tmp).1.is_empty());

        let here = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
        assert_eq!(complete("look at @src/edi", &titles, here), (9, vec!["src/editor.rs".into()]));
        assert_eq!(complete("/document Car", &titles, here), (10, vec!["Cargo.toml".into()]));
    }
}
