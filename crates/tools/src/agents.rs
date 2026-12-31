//! What a coding agent did in a project, from the conversations it logs.
//!
//! Claude Code keeps one JSON Lines file for each conversation in
//! `~/.claude/projects/<path>/`, where `<path>` is the project's full path with
//! every character but letters and digits turned into `-`. Only what was asked,
//! what the agent said, the tools it ran and the ones that failed are kept, and
//! anything that looks like a secret is left out.

use serde_json::Value;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

/// The most the conversations add to the material, in characters.
const MAX_CHARS: usize = 12_000;
const PROMPT_CHARS: usize = 600;
const SAID_CHARS: usize = 400;
const TOOL_CHARS: usize = 160;
const ERROR_CHARS: usize = 400;

/// Where Claude Code keeps its conversations: `$CLAUDE_CONFIG_DIR/projects`,
/// or `~/.claude/projects`.
pub fn root() -> Option<PathBuf> {
    let config = std::env::var_os("CLAUDE_CONFIG_DIR")
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|home| PathBuf::from(home).join(".claude")))?;
    Some(config.join("projects"))
}

/// The conversations held in `project` since `since`, as a Markdown section.
/// Empty when there are none.
pub async fn capture(project: &Path, since: SystemTime) -> String {
    match root() {
        Some(root) => capture_in(&root, project, since).await,
        None => String::new(),
    }
}

/// [`capture`], reading the conversations under `root`.
pub async fn capture_in(root: &Path, project: &Path, since: SystemTime) -> String {
    let project = std::fs::canonicalize(project).unwrap_or_else(|_| project.to_path_buf());
    let folder = encode(&project);
    let since = seconds(since);

    // A conversation begun in a subfolder is kept under that folder's name.
    let mut files = vec![];
    let Ok(mut dirs) = tokio::fs::read_dir(root).await else { return String::new() };
    while let Ok(Some(dir)) = dirs.next_entry().await {
        let name = dir.file_name().to_string_lossy().into_owned();
        if name != folder && !name.starts_with(&format!("{folder}-")) {
            continue;
        }
        let Ok(mut entries) = tokio::fs::read_dir(dir.path()).await else { continue };
        while let Ok(Some(entry)) = entries.next_entry().await {
            let path = entry.path();
            let changed = entry.metadata().await.ok().and_then(|m| m.modified().ok()).map(seconds);
            if path.extension().is_some_and(|e| e == "jsonl") && changed.is_some_and(|c| c >= since) {
                files.push(path);
            }
        }
    }

    let mut talks = vec![];
    for file in files {
        let Ok(text) = tokio::fs::read_to_string(&file).await else { continue };
        if let Some(talk) = read(&text, &project, since) {
            talks.push(talk);
        }
    }
    if talks.is_empty() {
        return String::new();
    }
    talks.sort_by(|a, b| a.0.cmp(&b.0));
    let count = talks.len();
    let lines: Vec<String> = talks.into_iter().flat_map(|(_, lines)| lines).collect();
    let plural = if count == 1 { "" } else { "s" };
    format!(
        "## Coding agent conversations\n{count} Claude Code conversation{plural}. \
         \"Asked\" is the developer, \"Agent\" the coding agent.\n\n{}\n",
        clip(&lines, MAX_CHARS).join("\n")
    )
}

/// One conversation: when it began, and its lines. None when nothing in it
/// happened in `project` after `since`.
fn read(text: &str, project: &Path, since: u64) -> Option<(String, Vec<String>)> {
    let mut lines = vec![];
    let mut first = None;
    let mut tools: HashMap<String, String> = HashMap::new();
    for record in text.lines().filter_map(|l| serde_json::from_str::<Value>(l).ok()) {
        let kind = record["type"].as_str().unwrap_or_default();
        if !matches!(kind, "user" | "assistant") || record["isSidechain"] == true || record["isMeta"] == true {
            continue;
        }
        let Some(stamp) = record["timestamp"].as_str() else { continue };
        let Ok(time) = chrono::DateTime::parse_from_rfc3339(stamp) else { continue };
        let inside = record["cwd"].as_str().is_some_and(|cwd| Path::new(cwd).starts_with(project));
        if time.timestamp() < since as i64 || !inside {
            continue;
        }
        if first.is_none() {
            first = Some(stamp.to_string());
            lines.push(format!("### Conversation of {}", time.format("%Y-%m-%d %H:%M UTC")));
        }
        let content = &record["message"]["content"];
        if let Some(text) = content.as_str() {
            if kind == "user" {
                lines.extend(asked(text));
            }
            continue;
        }
        for block in content.as_array().into_iter().flatten() {
            match (kind, block["type"].as_str().unwrap_or_default()) {
                ("user", "text") => lines.extend(asked(block["text"].as_str().unwrap_or_default())),
                ("user", "tool_result") if block["is_error"] == true => {
                    let tool = block["tool_use_id"].as_str().and_then(|id| tools.get(id)).map_or("A tool", String::as_str);
                    lines.push(format!("- {tool} failed: {}", short(&result(&block["content"]), ERROR_CHARS)));
                }
                ("assistant", "text") => {
                    let said = block["text"].as_str().unwrap_or_default();
                    if !said.trim().is_empty() {
                        lines.push(format!("- Agent: {}", short(said, SAID_CHARS)));
                    }
                }
                ("assistant", "tool_use") => {
                    let name = block["name"].as_str().unwrap_or("a tool").to_string();
                    if let Some(id) = block["id"].as_str() {
                        tools.insert(id.to_string(), name.clone());
                    }
                    lines.push(format!("- Agent ran {name}: {}", short(&tool_input(&block["input"]), TOOL_CHARS)));
                }
                _ => {}
            }
        }
    }
    Some((first?, lines))
}

/// What the developer asked. Text wrapped in a tag is from the tool itself,
/// such as command output or reminders.
fn asked(text: &str) -> Option<String> {
    let text = text.trim();
    (!text.is_empty() && !text.starts_with('<')).then(|| format!("- Asked: {}", short(text, PROMPT_CHARS)))
}

/// The part of a tool's input that says what it did.
fn tool_input(input: &Value) -> String {
    for key in ["command", "file_path", "path", "pattern", "url", "query", "description"] {
        if let Some(value) = input[key].as_str() {
            return value.to_string();
        }
    }
    input.to_string()
}

fn result(content: &Value) -> String {
    match content {
        Value::String(text) => text.clone(),
        Value::Array(parts) => parts.iter().filter_map(|p| p["text"].as_str()).collect::<Vec<_>>().join(" "),
        other => other.to_string(),
    }
}

/// One line of at most `max` characters, with secrets left out.
fn short(text: &str, max: usize) -> String {
    let line = redact(&text.split_whitespace().collect::<Vec<_>>().join(" "));
    if line.chars().count() <= max {
        return line;
    }
    let cut: String = line.chars().take(max).collect();
    format!("{cut} [...]")
}

/// Takes out words that look like keys and tokens, and the values given to
/// names such as `API_KEY=`.
fn redact(line: &str) -> String {
    const PREFIXES: &[&str] = &["sk-", "ghp_", "gho_", "ghs_", "github_pat_", "glpat-", "xoxb-", "xoxp-", "AIza", "AKIA"];
    const NAMES: &[&str] = &["key", "token", "secret", "password", "passwd"];
    let word = |w: &str| -> String {
        let bare = w.trim_matches(|c: char| !c.is_ascii_alphanumeric() && c != '_' && c != '-');
        if PREFIXES.iter().any(|p| bare.starts_with(p) && bare.len() >= p.len() + 8) {
            return w.replace(bare, "[secret]");
        }
        if let Some((name, value)) = w.split_once(['=', ':']) {
            let lower = name.to_lowercase();
            if !value.is_empty() && NAMES.iter().any(|n| lower.ends_with(n)) {
                let sep = &w[name.len()..name.len() + 1];
                return format!("{name}{sep}[secret]");
            }
        }
        w.to_string()
    };
    line.split(' ').map(word).collect::<Vec<_>>().join(" ")
}

/// The first and last lines, when there are more than `max` characters.
fn clip(lines: &[String], max: usize) -> Vec<String> {
    let total: usize = lines.iter().map(|l| l.chars().count() + 1).sum();
    if total <= max {
        return lines.to_vec();
    }
    let mut head = vec![];
    let mut used = 0;
    for line in lines {
        used += line.chars().count() + 1;
        if used > max / 2 {
            break;
        }
        head.push(line.clone());
    }
    let mut tail = vec![];
    used = 0;
    for line in lines[head.len()..].iter().rev() {
        used += line.chars().count() + 1;
        if used > max / 2 {
            break;
        }
        tail.push(line.clone());
    }
    tail.reverse();
    let left = lines.len() - head.len() - tail.len();
    head.push(format!("[... {left} lines left out ...]"));
    head.extend(tail);
    head
}

/// The folder name Claude Code gives a project.
fn encode(path: &Path) -> String {
    path.to_string_lossy().chars().map(|c| if c.is_ascii_alphanumeric() { c } else { '-' }).collect()
}

fn seconds(time: SystemTime) -> u64 {
    time.duration_since(UNIX_EPOCH).unwrap_or(Duration::ZERO).as_secs()
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn line(value: Value) -> String {
        format!("{value}\n")
    }

    fn at(minute: u32) -> String {
        format!("2026-12-30T10:{minute:02}:00.000Z")
    }

    #[test]
    fn a_project_folder_is_named_as_claude_code_names_it() {
        assert_eq!(encode(Path::new("/home/ada/my.app_2")), "-home-ada-my-app-2");
    }

    #[test]
    fn secrets_are_left_out() {
        assert_eq!(redact("export API_KEY=abc123 now"), "export API_KEY=[secret] now");
        assert_eq!(redact("token: sk-abcdefghijklmnop"), "token: [secret]");
        assert_eq!(redact("\"ghp_0123456789abcdef\""), "\"[secret]\"");
        assert_eq!(redact("the key: is fine, sk-short too"), "the key: is fine, sk-short too");
    }

    #[test]
    fn long_conversations_keep_their_start_and_end() {
        let lines: Vec<String> = (0..100).map(|i| format!("line {i:03}")).collect();
        let clipped = clip(&lines, 200);
        assert_eq!(clipped.first().unwrap(), "line 000");
        assert_eq!(clipped.last().unwrap(), "line 099");
        assert!(clipped.iter().any(|l| l.contains("lines left out")));
        assert_eq!(clip(&lines[..3], 200), lines[..3].to_vec());
    }

    #[tokio::test]
    async fn reads_what_was_asked_done_and_failed_in_the_project_only() {
        let tmp = tempfile::tempdir().unwrap();
        let project = tmp.path().join("todo-demo");
        std::fs::create_dir_all(project.join("src")).unwrap();
        let project = std::fs::canonicalize(&project).unwrap();
        let cwd = project.to_string_lossy().into_owned();
        let sub = project.join("src").to_string_lossy().into_owned();
        let root = tmp.path().join("projects");
        let folder = root.join(encode(&project));
        std::fs::create_dir_all(&folder).unwrap();

        let talk = [
            line(json!({"type": "user", "timestamp": at(1), "cwd": cwd, "message": {"role": "user", "content": "Before the session"}})),
            line(json!({"type": "user", "timestamp": at(10), "cwd": cwd, "message": {"role": "user", "content": "Fix the todo loader, API_KEY=hunter22"}})),
            line(json!({"type": "user", "timestamp": at(10), "cwd": cwd, "isMeta": true, "message": {"content": "a reminder"}})),
            line(json!({"type": "user", "timestamp": at(10), "cwd": cwd, "message": {"content": "<command-name>/clear</command-name>"}})),
            line(json!({"type": "assistant", "timestamp": at(11), "cwd": cwd, "message": {"content": [
                {"type": "thinking", "thinking": "private reasoning"},
                {"type": "text", "text": "I will run the tests."},
                {"type": "tool_use", "id": "t1", "name": "Bash", "input": {"command": "cargo test\n--workspace"}},
            ]}})),
            line(json!({"type": "user", "timestamp": at(12), "cwd": cwd, "message": {"content": [
                {"type": "tool_result", "tool_use_id": "t1", "is_error": true, "content": "error[E0308]: mismatched types"},
            ]}})),
            line(json!({"type": "user", "timestamp": at(12), "cwd": cwd, "message": {"content": [
                {"type": "tool_result", "tool_use_id": "t2", "content": "a file that was read"},
            ]}})),
            line(json!({"type": "assistant", "timestamp": at(13), "cwd": sub, "message": {"content": [
                {"type": "tool_use", "id": "t3", "name": "Edit", "input": {"file_path": "src/load.rs", "old_string": "a"}},
            ]}})),
            line(json!({"type": "assistant", "timestamp": at(14), "cwd": cwd, "isSidechain": true, "message": {"content": [
                {"type": "text", "text": "a subagent"},
            ]}})),
            "not json\n".into(),
        ]
        .concat();
        std::fs::write(folder.join("a.jsonl"), talk).unwrap();
        let elsewhere = root.join(format!("{}s", encode(&project)));
        std::fs::create_dir_all(&elsewhere).unwrap();
        let other = line(json!({"type": "user", "timestamp": at(10), "cwd": format!("{cwd}s"), "message": {"content": "another project"}}));
        std::fs::write(elsewhere.join("b.jsonl"), other).unwrap();

        let since = UNIX_EPOCH + Duration::from_secs(chrono::DateTime::parse_from_rfc3339(&at(5)).unwrap().timestamp() as u64);
        let text = capture_in(&root, &project, since).await;
        let expected = "## Coding agent conversations\n1 Claude Code conversation. \
            \"Asked\" is the developer, \"Agent\" the coding agent.\n\n\
            ### Conversation of 2026-12-30 10:10 UTC\n\
            - Asked: Fix the todo loader, API_KEY=[secret]\n\
            - Agent: I will run the tests.\n\
            - Agent ran Bash: cargo test --workspace\n\
            - Bash failed: error[E0308]: mismatched types\n\
            - Agent ran Edit: src/load.rs\n";
        assert_eq!(text, expected);

        let later = since + Duration::from_secs(3600);
        assert_eq!(capture_in(&root, &project, later).await, "", "nothing after the window");
        assert_eq!(capture_in(&tmp.path().join("none"), &project, since).await, "");
    }
}
