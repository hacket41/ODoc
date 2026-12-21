//! Describes the recent work in a git project, as material to document.

use anyhow::Context;
use std::path::Path;
use tokio::process::Command;

/// Files that tend to hold secrets or only noise.
const EXCLUDE: &[&str] = &[
    ":(exclude,glob)**/.env*",
    ":(exclude,glob)**/*.pem",
    ":(exclude,glob)**/*.key",
    ":(exclude,glob)**/*.lock",
    ":(exclude,glob)**/package-lock.json",
];

async fn git(dir: &Path, args: &[&str]) -> anyhow::Result<String> {
    let out = Command::new("git").arg("-C").arg(dir).args(args).output().await.context("can't run git")?;
    anyhow::ensure!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr).trim());
    Ok(String::from_utf8_lossy(&out.stdout).into_owned())
}

/// Uncommitted changes plus the commits of the last day. Empty when there is
/// nothing new.
pub async fn capture(dir: &Path) -> anyhow::Result<String> {
    git(dir, &["rev-parse", "--git-dir"])
        .await
        .with_context(|| format!("{} is not a git project", dir.display()))?;

    let has_commits = git(dir, &["rev-parse", "--verify", "-q", "HEAD"]).await.is_ok();
    let paths = |args: &[&'static str]| [args, &["--", "."], EXCLUDE].concat();

    let mut parts = vec![];
    if has_commits {
        parts.push(("Commits of the last day", git(dir, &["log", "--since=24 hours ago", "--format=%h %s%n%b", "-n", "30"]).await?));
        parts.push(("Uncommitted changes", git(dir, &paths(&["diff", "--no-ext-diff", "--no-color", "HEAD"])).await?));
    }
    parts.push(("New files", git(dir, &paths(&["ls-files", "--others", "--exclude-standard"])).await?));
    if has_commits {
        let log = paths(&["log", "--since=24 hours ago", "-n", "30", "-p", "--no-ext-diff", "--no-color", "--format=commit %h %s"]);
        parts.push(("Changes in those commits", git(dir, &log).await?));
    }

    let text: String = parts
        .iter()
        .filter(|(_, body)| !body.trim().is_empty())
        .map(|(title, body)| format!("## {title}\n{}\n\n", body.trim()))
        .collect();
    if text.is_empty() {
        return Ok(text);
    }
    let name = dir.file_name().unwrap_or_default().to_string_lossy();
    Ok(format!("# Project {name}\n\n{text}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    async fn run(dir: &Path, args: &[&str]) {
        let id = ["-c", "user.name=t", "-c", "user.email=t@example.com", "-c", "commit.gpgsign=false"];
        git(dir, &[&id, args].concat()).await.unwrap();
    }

    #[tokio::test]
    async fn captures_work_but_not_secrets() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path();
        assert!(capture(dir).await.is_err());

        run(dir, &["init", "-q"]).await;
        assert_eq!(capture(dir).await.unwrap(), "");
        std::fs::write(dir.join("a.rs"), "fn old() {}\n").unwrap();
        std::fs::write(dir.join(".env"), "TOKEN=old\n").unwrap();
        run(dir, &["add", "."]).await;
        run(dir, &["commit", "-qm", "first step"]).await;
        std::fs::write(dir.join("a.rs"), "fn new() {}\n").unwrap();
        std::fs::write(dir.join(".env"), "TOKEN=hunter2\n").unwrap();

        let text = capture(dir).await.unwrap();
        assert!(text.contains("first step") && text.contains("+fn new() {}"));
        assert!(!text.contains("TOKEN"));
    }
}
