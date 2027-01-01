//! What can be typed after a slash.

use crate::session::Session;
use crate::setup;
use crate::style::{bold, dim};
use engine::settings::parse_path;
use engine::Settings;
use std::path::PathBuf;

pub struct Command {
    pub name: &'static str,
    pub takes: &'static str,
    pub about: &'static str,
}

const fn command(name: &'static str, takes: &'static str, about: &'static str) -> Command {
    Command { name, takes, about }
}

pub const COMMANDS: &[Command] = &[
    command("help", "", "Show commands and keys"),
    command("save", "", "Save this conversation to the vault as notes"),
    command("document", "<file>", "Turn a file into notes"),
    command("start", "[folder]", "Begin documenting a coding session in a git project"),
    command("stop", "[folder]", "Turn the work since /start into notes"),
    command("project", "[folder]", "Turn the last day of git work into notes"),
    command("notes", "[words]", "List or search notes"),
    command("open", "<title>", "Show a note"),
    command("mistakes", "", "Past mistakes, most frequent first"),
    command("model", "[name]", "Choose a model"),
    command("login", "[provider]", "Choose a provider and set its key"),
    command("vault", "[folder]", "Use another vault"),
    command("where", "[folder]", "Show where notes of this project are written"),
    command("export", "", "Save the notes as a dataset for fine-tuning"),
    command("status", "", "Show the settings in use"),
    command("new", "", "Start a new conversation"),
    command("exit", "", "Leave. Ctrl+D does the same"),
];

/// The start of a name is enough when only one command has it.
fn full_name(typed: &str) -> anyhow::Result<&'static str> {
    let typed = match typed {
        "clear" => "new",
        "quit" => "exit",
        other => other,
    };
    let fitting: Vec<&'static str> = COMMANDS.iter().map(|c| c.name).filter(|n| n.starts_with(typed)).collect();
    match fitting[..] {
        [one] => Ok(one),
        _ if fitting.contains(&typed) => Ok(fitting.into_iter().find(|n| *n == typed).unwrap_or_default()),
        [] => anyhow::bail!("there is no /{typed}. /help lists the commands"),
        _ => anyhow::bail!("/{typed} could be /{}", fitting.join(" or /")),
    }
}

/// Runs a command. False ends the conversation.
pub async fn run(session: &mut Session, line: &str) -> anyhow::Result<bool> {
    let (name, rest) = line.split_once(char::is_whitespace).unwrap_or((line, ""));
    let rest = rest.trim();
    match full_name(name)? {
        "help" => help(),
        "save" => session.save_talk().await?,
        "document" => {
            anyhow::ensure!(!rest.is_empty(), "name a file, such as /document session.txt");
            let text = std::fs::read_to_string(folder(rest)?).map_err(|e| anyhow::anyhow!("can't read {rest}: {e}"))?;
            anyhow::ensure!(!text.trim().is_empty(), "{rest} is empty");
            session.document(text).await?;
        }
        "start" => session.start(&project(rest)?).await?,
        "stop" => session.stop(&project(rest)?, false).await?,
        "project" => {
            let folder = project(rest)?;
            let text = tools::project::capture(&folder).await?;
            session.project(&folder, text).await?;
        }
        "notes" => {
            session.load_notes().await?;
            session.list_notes(rest);
        }
        "open" => {
            anyhow::ensure!(!rest.is_empty(), "name a note. Tab completes the title");
            session.open_note(rest)?;
        }
        "mistakes" => session.list_mistakes(),
        "model" => session.choose_model(rest).await?,
        "login" => session.login(Some(rest).filter(|r| !r.is_empty())).await?,
        "vault" => {
            let path = if rest.is_empty() { setup::ask_vault()? } else { folder(rest)? };
            session.use_vault(path).await?;
        }
        "where" => session.show_folders(&project(rest)?),
        "export" => session.export().await?,
        "status" => session.show_status(),
        "new" => session.start_again(),
        "exit" => return Ok(false),
        other => unreachable!("/{other} is listed but does nothing"),
    }
    Ok(true)
}

/// The folder named, or the current one.
fn project(text: &str) -> anyhow::Result<PathBuf> {
    if text.is_empty() {
        return Ok(std::env::current_dir()?);
    }
    folder(text)
}

/// A path from the home folder, the root, or the current folder.
fn folder(text: &str) -> anyhow::Result<PathBuf> {
    if text.starts_with('~') {
        return parse_path(text);
    }
    Ok(std::path::absolute(text)?)
}

fn help() {
    for c in COMMANDS {
        let name = format!("/{} {}", c.name, c.takes);
        println!("  {}{}", bold(&format!("{name:<22}")), dim(c.about));
    }
    println!();
    for (keys, about) in [
        ("@path", "Add a file to the question. Tab completes the path"),
        ("Alt+Enter, Ctrl+J", "New line"),
        ("Up, Ctrl+R", "Earlier questions"),
        ("Esc, Ctrl+C", "Stop an answer"),
    ] {
        println!("  {}{}", bold(&format!("{keys:<22}")), dim(about));
    }
    println!("\n  {}", dim(&format!("Settings are shared with the desktop app: {}", engine::settings::config_path().display())));
}

/// Changes the saved settings, and gives them with this run's overrides.
pub fn save(session: &mut Session, change: impl FnOnce(&mut Settings)) -> anyhow::Result<()> {
    Settings::update(change)?;
    session.settings = session.overrides.load()?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_clear_start_of_a_name_is_enough() {
        assert_eq!(full_name("mi").unwrap(), "mistakes");
        assert_eq!(full_name("quit").unwrap(), "exit");
        assert!(full_name("mo").is_ok() && full_name("m").unwrap_err().to_string().contains("/mistakes or /model"));
        assert!(full_name("nope").is_err() && full_name("").is_err());
    }

    #[tokio::test]
    async fn every_listed_command_exists() {
        // A name that is listed but not handled would panic here. The ones that
        // change something or ask a question are left out.
        let mut session = Session::new(crate::Overrides::default()).unwrap();
        for name in ["help", "status", "where", "mistakes", "document", "open", "save", "stop /nowhere"] {
            let _ = run(&mut session, name).await;
        }
        assert!(!run(&mut session, "exit").await.unwrap());
    }

    #[tokio::test]
    async fn a_session_with_no_work_closes_without_a_model() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path().to_string_lossy().into_owned();
        let git = |args: &[&str]| std::process::Command::new("git").arg("-C").arg(&dir).args(args).output().unwrap();
        git(&["init", "-q"]);
        let mut session = Session::new(crate::Overrides::default()).unwrap();
        assert!(run(&mut session, &format!("stop {dir}")).await.is_err(), "nothing to stop yet");
        run(&mut session, &format!("start {dir}")).await.unwrap();
        assert!(tools::project::running(tmp.path()).await.unwrap().is_some());
        run(&mut session, &format!("sto {dir}")).await.unwrap();
        assert!(tools::project::running(tmp.path()).await.unwrap().is_none());
    }
}
