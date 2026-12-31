//! Describes the recent work in a git project, as material to document.

use anyhow::Context;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime, UNIX_EPOCH};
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

/// Which work to describe.
enum Range {
    /// Commits after a time git understands, such as `24 hours ago` or `@1700000000`.
    Since(String),
    /// Everything after this commit, committed or not.
    From(String),
}

/// Uncommitted changes plus the commits of the last day, and what coding agents
/// were asked and did in that time. Empty when there is nothing new.
pub async fn capture(dir: &Path) -> anyhow::Result<String> {
    let since = SystemTime::now() - Duration::from_secs(24 * 3600);
    collect(dir, Range::Since("24 hours ago".into()), since, "of the last day", None).await
}

/// The work since `session` began, and what coding agents were asked and did
/// in it. Empty when there is nothing new.
pub async fn capture_session(dir: &Path, session: &Session) -> anyhow::Result<String> {
    let base = match &session.commit {
        Some(commit) if git(dir, &["cat-file", "-e", &format!("{commit}^{{commit}}")]).await.is_ok() => Some(commit),
        // No commit at the start, or it was rebased away: go by the time.
        _ => None,
    };
    let range = match base {
        Some(commit) => Range::From(commit.clone()),
        None => Range::Since(format!("@{}", seconds(session.started))),
    };
    let length = format!("A coding session of {}.", duration(session.age()));
    collect(dir, range, session.started, "in this session", Some(length)).await
}

async fn collect(dir: &Path, range: Range, since: SystemTime, when: &str, intro: Option<String>) -> anyhow::Result<String> {
    git(dir, &["rev-parse", "--git-dir"])
        .await
        .with_context(|| format!("{} is not a git project", dir.display()))?;

    let has_commits = git(dir, &["rev-parse", "--verify", "-q", "HEAD"]).await.is_ok();
    let paths = |args: &[&str]| -> Vec<String> {
        [args, &["--", "."], EXCLUDE].concat().into_iter().map(String::from).collect()
    };
    let run = |args: Vec<String>| async move {
        let args: Vec<&str> = args.iter().map(String::as_str).collect();
        git(dir, &args).await
    };

    let mut parts = vec![];
    match (&range, has_commits) {
        (_, false) => {}
        (Range::Since(time), true) => {
            let since = format!("--since={time}");
            let log = vec!["log".into(), since.clone(), "--format=%h %an: %s%n%b".into(), "-n".into(), "30".into()];
            parts.push((format!("Commits {when}"), run(log).await?));
            parts.push(("Uncommitted changes".into(), run(paths(&["diff", "--no-ext-diff", "--no-color", "HEAD"])).await?));
        }
        (Range::From(commit), true) => {
            let log = vec!["log".into(), format!("{commit}..HEAD"), "--format=%h %an: %s%n%b".into(), "-n".into(), "30".into()];
            parts.push((format!("Commits {when}"), run(log).await?));
            parts.push((format!("Changes {when}"), run(paths(&["diff", "--no-ext-diff", "--no-color", commit])).await?));
        }
    }
    // What a coding agent was asked and did, before the long diffs.
    let talk = crate::agents::capture(dir, since).await;
    let at = parts.len().min(1);
    parts.insert(at, (String::new(), talk));
    parts.push(("New files".into(), run(paths(&["ls-files", "--others", "--exclude-standard"])).await?));
    if let (Range::Since(time), true) = (&range, has_commits) {
        let since = format!("--since={time}");
        let log = paths(&["log", &since, "-n", "30", "-p", "--no-ext-diff", "--no-color", "--format=commit %h %an: %s"]);
        parts.push(("Changes in those commits".into(), run(log).await?));
    }

    let text: String = parts
        .iter()
        .filter(|(_, body)| !body.trim().is_empty())
        .map(|(title, body)| match title.is_empty() {
            true => format!("{}\n\n", body.trim()),
            false => format!("## {title}\n{}\n\n", body.trim()),
        })
        .collect();
    if text.is_empty() {
        return Ok(text);
    }
    let name = name(dir);
    // `agent_core` files the notes under the project this heading names.
    let intro = intro.map(|i| format!("{i}\n\n")).unwrap_or_default();
    Ok(format!("# Project {name}\n\n{intro}{text}"))
}

/// The project's folder name, from its full path, so `.` and `src/..` name it too.
pub fn name(dir: &Path) -> String {
    let full = std::fs::canonicalize(dir).or_else(|_| std::path::absolute(dir)).unwrap_or_else(|_| dir.to_path_buf());
    full.file_name().unwrap_or(full.as_os_str()).to_string_lossy().into_owned()
}

/// A coding session: begun with [`start`], documented and closed with [`end`].
/// It is kept in the project's git folder, so the desktop app and `odoc` share it
/// and nothing lands among the project's files.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Session {
    pub started: SystemTime,
    /// What HEAD was at the start; none in a project without commits.
    pub commit: Option<String>,
}

impl Session {
    pub fn age(&self) -> Duration {
        self.started.elapsed().unwrap_or_default()
    }

    fn write(&self) -> String {
        let commit = self.commit.as_deref().map(|c| format!("commit {c}\n")).unwrap_or_default();
        format!("started {}\n{commit}", seconds(self.started))
    }

    fn read(text: &str) -> Option<Self> {
        let mut started = None;
        let mut commit = None;
        for line in text.lines() {
            match line.split_once(' ') {
                Some(("started", secs)) => started = Some(UNIX_EPOCH + Duration::from_secs(secs.trim().parse().ok()?)),
                Some(("commit", c)) if !c.trim().is_empty() => commit = Some(c.trim().to_string()),
                _ => {}
            }
        }
        Some(Self { started: started?, commit })
    }
}

fn seconds(time: SystemTime) -> u64 {
    time.duration_since(UNIX_EPOCH).unwrap_or_default().as_secs()
}

/// Such as `1 h 5 min`, or `less than a minute`.
pub fn duration(d: Duration) -> String {
    let minutes = d.as_secs() / 60;
    match (minutes / 60, minutes % 60) {
        (0, 0) => "less than a minute".into(),
        (0, m) => format!("{m} min"),
        (h, 0) => format!("{h} h"),
        (h, m) => format!("{h} h {m} min"),
    }
}

async fn mark(dir: &Path) -> anyhow::Result<PathBuf> {
    let path = git(dir, &["rev-parse", "--path-format=absolute", "--git-path", "odoc-session"])
        .await
        .with_context(|| format!("{} is not a git project", dir.display()))?;
    Ok(PathBuf::from(path.trim()))
}

/// The session running in the project, if there is one.
pub async fn running(dir: &Path) -> anyhow::Result<Option<Session>> {
    match tokio::fs::read_to_string(mark(dir).await?).await {
        Ok(text) => Ok(Session::read(&text)),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(e).context("can't read the session"),
    }
}

/// Begins a session now, or gives the one already running.
pub async fn start(dir: &Path) -> anyhow::Result<Session> {
    if let Some(session) = running(dir).await? {
        return Ok(session);
    }
    let commit = git(dir, &["rev-parse", "--verify", "-q", "HEAD"]).await.ok().map(|c| c.trim().to_string());
    // Whole seconds, as it is saved.
    let started = UNIX_EPOCH + Duration::from_secs(seconds(SystemTime::now()));
    let session = Session { started, commit };
    tokio::fs::write(mark(dir).await?, session.write()).await.context("can't save the session")?;
    Ok(session)
}

/// Closes the session. Nothing happens when none is running.
pub async fn end(dir: &Path) -> anyhow::Result<()> {
    match tokio::fs::remove_file(mark(dir).await?).await {
        Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(e).context("can't close the session"),
        _ => Ok(()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    async fn run(dir: &Path, args: &[&str]) {
        let id = ["-c", "user.name=Ada", "-c", "user.email=ada@example.com", "-c", "commit.gpgsign=false"];
        git(dir, &[&id, args].concat()).await.unwrap();
    }

    #[tokio::test]
    async fn a_project_is_named_after_its_folder_however_it_is_given() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path().join("todo-demo");
        std::fs::create_dir_all(dir.join("src")).unwrap();
        assert_eq!(name(&dir), "todo-demo");
        assert_eq!(name(&dir.join("src/..")), "todo-demo");
        assert_eq!(name(&dir.join(".")), "todo-demo");

        run(&dir, &["init", "-q"]).await;
        std::fs::write(dir.join("a.rs"), "fn a() {}\n").unwrap();
        let text = capture(&dir.join(".")).await.unwrap();
        assert!(text.starts_with("# Project todo-demo\n"), "{text}");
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
        run(dir, &["commit", "-qm", "first step\n\nCo-Authored-By: Some Agent <agent@example.com>"]).await;
        std::fs::write(dir.join("a.rs"), "fn new() {}\n").unwrap();
        std::fs::write(dir.join(".env"), "TOKEN=hunter2\n").unwrap();

        let text = capture(dir).await.unwrap();
        assert!(text.contains("+fn new() {}"));
        assert!(text.contains("Ada: first step"), "commits name their author: {text}");
        assert!(text.contains("Co-Authored-By: Some Agent"), "and keep their trailers: {text}");
        assert!(!text.contains("TOKEN"));
    }

    #[tokio::test]
    async fn a_session_describes_only_its_own_work() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path();
        assert!(start(dir).await.is_err());

        run(dir, &["init", "-q"]).await;
        std::fs::write(dir.join("a.rs"), "fn before() {}\n").unwrap();
        run(dir, &["add", "."]).await;
        run(dir, &["commit", "-qm", "before the session"]).await;

        assert_eq!(running(dir).await.unwrap(), None);
        let session = start(dir).await.unwrap();
        assert_eq!(start(dir).await.unwrap(), session, "a second start keeps the first");
        assert_eq!(running(dir).await.unwrap().as_ref(), Some(&session));
        assert_eq!(capture_session(dir, &session).await.unwrap(), "");
        let status = git(dir, &["status", "--porcelain"]).await.unwrap();
        assert!(status.is_empty(), "the session is not among the project's files: {status}");

        std::fs::write(dir.join("a.rs"), "fn during() {}\n").unwrap();
        run(dir, &["commit", "-qam", "in the session"]).await;
        std::fs::write(dir.join("a.rs"), "fn after() {}\n").unwrap();
        std::fs::write(dir.join(".env"), "TOKEN=hunter2\n").unwrap();

        let text = capture_session(dir, &session).await.unwrap();
        assert!(text.contains("A coding session of less than a minute."));
        assert!(text.contains("Ada: in the session") && !text.contains("before the session"));
        assert!(text.contains("-fn before() {}") && text.contains("+fn after() {}"));
        assert!(!text.contains("TOKEN"));

        end(dir).await.unwrap();
        assert_eq!(running(dir).await.unwrap(), None);
        end(dir).await.unwrap();
    }

    #[tokio::test]
    async fn a_session_without_its_commit_goes_by_the_time() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path();
        run(dir, &["init", "-q"]).await;
        let session = Session { started: SystemTime::now() - Duration::from_secs(3700), commit: Some("0".repeat(40)) };
        std::fs::write(dir.join("b.rs"), "fn b() {}\n").unwrap();
        run(dir, &["add", "."]).await;
        run(dir, &["commit", "-qm", "rebased later"]).await;
        let text = capture_session(dir, &session).await.unwrap();
        assert!(text.contains("of 1 h 1 min") && text.contains("rebased later") && text.contains("+fn b() {}"));
    }

    #[test]
    fn a_session_is_read_back_as_written() {
        let session = Session { started: UNIX_EPOCH + Duration::from_secs(1_700_000_000), commit: Some("abc".into()) };
        assert_eq!(Session::read(&session.write()), Some(session));
        let bare = Session { commit: None, ..Session::read("started 5\n").unwrap() };
        assert_eq!(Session::read(&bare.write()), Some(bare));
        assert_eq!(Session::read("commit abc\n"), None);
        assert_eq!(duration(Duration::from_secs(7200)), "2 h");
        assert_eq!(duration(Duration::from_secs(300)), "5 min");
    }
}
