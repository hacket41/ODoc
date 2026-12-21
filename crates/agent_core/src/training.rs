//! Turns the vault into a chat-format JSONL dataset that fine-tuning tools
//! (Unsloth, Axolotl, TRL) read directly.

use crate::note::{Note, NoteKind};
use serde_json::json;

const SYSTEM: &str = "You are a careful programming assistant who remembers this developer's past mistakes.";

/// One JSON object per line. Summaries are left out: they describe sessions,
/// not something to do better.
pub fn to_jsonl(notes: &[Note]) -> String {
    notes
        .iter()
        .filter_map(example)
        .map(|(user, assistant)| {
            let line = json!({"messages": [
                {"role": "system", "content": SYSTEM},
                {"role": "user", "content": user},
                {"role": "assistant", "content": assistant},
            ]});
            format!("{line}\n")
        })
        .collect()
}

fn example(note: &Note) -> Option<(String, String)> {
    if note.content.trim().is_empty() {
        return None;
    }
    let title = &note.title;
    match note.kind {
        NoteKind::Error => {
            let mistake = note.section("What went wrong").unwrap_or_else(|| title.clone());
            let answer = ["Cause", "Fix", "Prevention"]
                .iter()
                .filter_map(|h| note.section(h).map(|t| format!("{h}: {t}")))
                .collect::<Vec<_>>()
                .join("\n\n");
            let answer = if answer.is_empty() { note.content.clone() } else { answer };
            Some((format!("I ran into this problem: {mistake}\n\nWhat caused it and how do I avoid it?"), answer))
        }
        NoteKind::Pattern => Some((format!("When and how should I use this pattern: {title}?"), note.content.clone())),
        NoteKind::Lesson => Some((format!("What should I remember about {title}?"), note.content.clone())),
        NoteKind::Summary => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dataset_is_valid_jsonl() {
        let error = Note::new(NoteKind::Error, "E", "## What went wrong\nA \"quote\"\n\n## Fix\nDo\nthis");
        let summary = Note::new(NoteKind::Summary, "S", "x");
        let out = to_jsonl(&[error, summary]);
        assert_eq!(out.lines().count(), 1);
        let row: serde_json::Value = serde_json::from_str(out.trim()).unwrap();
        assert_eq!(row["messages"][2]["content"], "Fix: Do\nthis");
    }
}
