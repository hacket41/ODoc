use serde::{Deserialize, Serialize};

const RELATED: &str = "## Related";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum NoteKind {
    Pattern,
    Error,
    Lesson,
    Summary,
}

impl NoteKind {
    pub const ALL: [NoteKind; 4] = [Self::Pattern, Self::Error, Self::Lesson, Self::Summary];

    /// Folder the notes live in; also the title of the category's index note.
    pub fn folder(self) -> &'static str {
        match self {
            Self::Pattern => "Coding Patterns",
            Self::Error => "Coding Errors",
            Self::Lesson => "Things Learned",
            Self::Summary => "Final Summaries",
        }
    }

    pub fn slug(self) -> &'static str {
        match self {
            Self::Pattern => "coding-pattern",
            Self::Error => "coding-error",
            Self::Lesson => "thing-learned",
            Self::Summary => "final-summary",
        }
    }

    pub fn color(self) -> &'static str {
        match self {
            Self::Pattern => "#94a86b",
            Self::Error => "#d9694f",
            Self::Lesson => "#e3b04b",
            Self::Summary => "#8fa9a3",
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Note {
    pub title: String,
    pub kind: NoteKind,
    pub content: String,
    pub tags: Vec<String>,
    pub links: Vec<String>,
    pub created: String,
    /// How many times this came up. A repeated mistake counts for more in recall.
    pub occurrences: u32,
    /// Frontmatter lines added by hand, written back untouched.
    pub extra: Vec<String>,
    /// The project the work was on, when it came from one.
    pub project: Option<String>,
    /// Title of the session's summary: the session the note was written in.
    pub session: Option<String>,
    /// Where the store keeps the note, relative to the vault, with `/` between
    /// folders. Set when a note is read; not written into the note.
    pub file: Option<String>,
}

impl Note {
    pub fn new(kind: NoteKind, title: &str, content: impl Into<String>) -> Self {
        Self {
            title: clean_title(title),
            kind,
            content: content.into(),
            tags: vec![],
            links: vec![],
            created: today(),
            occurrences: 1,
            extra: vec![],
            project: None,
            session: None,
            file: None,
        }
    }

    pub fn add_link(&mut self, title: &str) {
        let same = |t: &str| t.eq_ignore_ascii_case(title);
        if !same(&self.title) && !self.links.iter().any(|l| same(l)) {
            self.links.push(title.to_string());
        }
    }

    pub fn add_tags<'a>(&mut self, tags: impl IntoIterator<Item = &'a String>) {
        for tag in tags {
            let tag = clean_tag(tag);
            if !tag.is_empty() && tag != self.kind.slug() && !self.tags.contains(&tag) {
                self.tags.push(tag);
            }
        }
    }

    /// Text under a `## heading`, up to the next one.
    pub fn section(&self, heading: &str) -> Option<String> {
        let mut lines = self.content.lines().skip_while(|l| l.trim() != format!("## {heading}"));
        lines.next()?;
        let text = lines.take_while(|l| !l.starts_with("## ")).collect::<Vec<_>>().join("\n");
        Some(text.trim().to_string()).filter(|t| !t.is_empty())
    }

    pub fn to_markdown(&self) -> String {
        let mut tags = vec![self.kind.slug().to_string()];
        tags.extend(self.tags.iter().cloned());
        let mut out = format!("---\ntype: {}\n", self.kind.slug());
        for (key, value) in [("project", &self.project), ("session", &self.session)] {
            if let Some(value) = value {
                out.push_str(&format!("{key}: {value}\n"));
            }
        }
        out.push_str(&format!(
            "created: {}\noccurrences: {}\ntags: [{}]\n",
            self.created,
            self.occurrences,
            tags.join(", ")
        ));
        for line in &self.extra {
            out.push_str(line);
            out.push('\n');
        }
        out.push_str("---\n\n");
        out.push_str(self.content.trim());
        out.push('\n');
        if !self.links.is_empty() {
            out.push_str(&format!("\n{RELATED}\n\n"));
            for link in &self.links {
                out.push_str(&format!("- [[{link}]]\n"));
            }
        }
        out
    }

    /// Reads a note back, including one that was edited in Obsidian.
    pub fn from_markdown(title: &str, kind: NoteKind, text: &str) -> Self {
        let text = text.replace("\r\n", "\n");
        let mut note = Self { created: String::new(), ..Self::new(kind, title, "") };
        note.title = title.to_string();

        let (front, body) = match text.strip_prefix("---\n").and_then(|rest| rest.split_once("\n---")) {
            Some((front, body)) => (front.to_string(), body.to_string()),
            None => (String::new(), text),
        };

        let mut key = String::new();
        for line in front.lines() {
            let nested = line.starts_with([' ', '\t', '-']);
            if !nested {
                key = line.split(':').next().unwrap_or_default().trim().to_string();
            }
            let value = line.split_once(':').map(|(_, v)| v.trim()).unwrap_or_default();
            match key.as_str() {
                "tags" => {
                    let list = if nested { line.trim().trim_start_matches('-') } else { value };
                    let tags: Vec<String> =
                        list.trim().trim_matches(['[', ']']).split(',').map(String::from).collect();
                    note.add_tags(&tags);
                }
                "created" => note.created = value.to_string(),
                "project" | "session" if !nested => {
                    let value = Some(value.trim_matches(['"', '\'']).trim().to_string()).filter(|v| !v.is_empty());
                    if key == "project" { note.project = value } else { note.session = value }
                }
                "occurrences" => note.occurrences = value.parse().unwrap_or(1).max(1),
                "type" => {}
                _ => note.extra.push(line.to_string()),
            }
        }

        let mut content = vec![];
        let mut in_related = false;
        for line in body.lines() {
            if line.trim() == RELATED {
                in_related = true;
                continue;
            }
            let link = line.trim().strip_prefix("- [[").and_then(|l| l.strip_suffix("]]"));
            match link {
                Some(link) if in_related => note.add_link(link),
                _ if in_related && line.trim().is_empty() => {}
                _ => {
                    in_related = false;
                    content.push(line);
                }
            }
        }
        note.content = content.join("\n").trim().to_string();
        note
    }
}

pub fn today() -> String {
    chrono::Local::now().format("%Y-%m-%d").to_string()
}

/// Makes a title that is valid as a file name and inside `[[ ]]` alike, so the
/// two always match.
pub fn clean_title(raw: &str) -> String {
    let spaced: String = raw
        .chars()
        .map(|c| if c.is_control() || "*\"\\/<>:|?#^[]`".contains(c) { ' ' } else { c })
        .collect();
    let joined = spaced.split_whitespace().collect::<Vec<_>>().join(" ");
    let short: String = joined.trim_start_matches(['.', ' ']).chars().take(80).collect();
    let short = short.trim().trim_end_matches('.').trim();
    if short.is_empty() { "Untitled".into() } else { short.to_string() }
}

fn clean_tag(raw: &str) -> String {
    let tag: String = raw
        .trim()
        .trim_matches(['"', '\'', '#'])
        .to_lowercase()
        .chars()
        .map(|c| if c.is_alphanumeric() || "-_/".contains(c) { c } else { '-' })
        .collect();
    let tag = tag.trim_matches('-').to_string();
    // Obsidian does not accept tags made of digits only.
    if tag.chars().all(|c| c.is_ascii_digit()) { String::new() } else { tag }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn markdown_round_trip() {
        let mut note = Note::new(NoteKind::Error, "Borrow: held [across] await", "Text\n\n## Fix\nDrop it.");
        note.add_tags(&["Rust Async".to_string(), "42".to_string()]);
        note.add_link("Other");
        note.occurrences = 3;
        note.project = Some("todo-demo".into());
        note.session = Some("2026-12-24 Fixed the todo list".into());
        assert_eq!(note.title, "Borrow held across await");
        let back = Note::from_markdown(&note.title, NoteKind::Error, &note.to_markdown());
        assert_eq!(back, note);
        assert_eq!(back.section("Fix").as_deref(), Some("Drop it."));
        assert!(note.to_markdown().contains("\nproject: todo-demo\nsession: 2026-12-24 Fixed the todo list\n"));

        let quoted = Note::from_markdown("T", NoteKind::Error, "---\nproject: \"my app\"\nsession:\n---\nBody\n");
        assert_eq!((quoted.project.as_deref(), quoted.session), (Some("my app"), None));
        assert!(quoted.extra.is_empty());
    }

    #[test]
    fn keeps_edits_made_in_obsidian() {
        let text = "---\ntags:\n  - coding-error\n  - rust\naliases:\n  - foo\n---\nBody\n\n## Related\n\n- [[A]]\n\nMy own thoughts\n";
        let note = Note::from_markdown("T", NoteKind::Error, text);
        assert_eq!(note.tags, ["rust"]);
        assert_eq!(note.links, ["A"]);
        assert_eq!(note.extra, ["aliases:", "  - foo"]);
        assert!(note.content.contains("My own thoughts"));
    }

    #[test]
    fn titles_cannot_leave_the_vault() {
        assert_eq!(clean_title("../../etc/passwd"), "etc passwd");
        assert_eq!(clean_title("???"), "Untitled");
    }
}
