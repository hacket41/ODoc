//! `odoc`: ODoc in the terminal.

mod banner;
mod answer;
mod commands;
mod editor;
mod render;
mod session;
mod setup;
mod style;

use anyhow::Context;
use clap::{Args, Parser, Subcommand};
use engine::provider::{CUSTOM, OLLAMA};
use engine::Settings;
use session::Session;
use std::io::{IsTerminal, Read};
use std::path::PathBuf;

/// Documents coding sessions as linked Obsidian notes, and recalls past mistakes.
///
/// Without a command it starts a conversation.
#[derive(Parser)]
#[command(name = "odoc", version, args_conflicts_with_subcommands = false)]
struct Cli {
    /// Answer one question and stop. Text piped in is added to it
    #[arg(short = 'p', long = "print", value_name = "QUESTION")]
    question: Option<String>,
    #[command(flatten)]
    overrides: Overrides,
    #[command(subcommand)]
    command: Option<Command>,
}

#[derive(Subcommand)]
enum Command {
    /// Turn a file, or text piped in, into notes
    Document {
        /// The file; leave it out to read what is piped in
        file: Option<PathBuf>,
    },
    /// Begin documenting a coding session in a git project
    Start {
        /// The project; the current folder if left out
        folder: Option<PathBuf>,
    },
    /// Turn the work since `odoc start` into notes, and end the session
    Stop {
        /// The project; the current folder if left out
        folder: Option<PathBuf>,
        /// Print the material and send nothing
        #[arg(long)]
        show: bool,
    },
    /// Turn the last day of work in a git project into notes
    Project {
        /// The project; the current folder if left out
        folder: Option<PathBuf>,
        /// Print the material and send nothing
        #[arg(long)]
        show: bool,
    },
    /// List notes, or the ones that match
    Notes { query: Vec<String> },
    /// Show a note
    Open { title: Vec<String> },
    /// List past mistakes, most frequent first
    Mistakes,
    /// Choose a provider and save its API key
    Login { provider: Option<String> },
    /// List the models of the provider
    Models,
    /// Show where notes go, or save another vault folder
    Vault {
        /// The vault to use from now on; leave it out to see the one in use
        folder: Option<PathBuf>,
        /// The project whose notes folder to show; the current folder if left out
        #[arg(long, value_name = "FOLDER", conflicts_with = "folder")]
        project: Option<PathBuf>,
    },
    /// Save the notes as a dataset for fine-tuning
    Export,
    /// Show the settings in use
    Status,
}

/// For this run only; the saved settings stay as they are.
#[derive(Args, Clone, Default)]
pub struct Overrides {
    /// Vault folder, for this run
    #[arg(long, global = true, value_name = "FOLDER")]
    vault: Option<PathBuf>,
    /// Provider, for this run
    #[arg(long, global = true, env = "ODOC_PROVIDER")]
    provider: Option<String>,
    /// Model, for this run
    #[arg(long, global = true, env = "ODOC_MODEL")]
    model: Option<String>,
}

impl Overrides {
    pub fn load(&self) -> anyhow::Result<Settings> {
        let mut settings = Settings::load();
        self.apply(&mut settings, |name| std::env::var(name).ok().filter(|v| !v.is_empty()))?;
        Ok(settings)
    }

    fn apply(&self, settings: &mut Settings, var: impl Fn(&str) -> Option<String>) -> anyhow::Result<()> {
        if let Some(vault) = &self.vault {
            settings.vault_path = Some(std::path::absolute(vault)?);
        }
        if let Some(id) = &self.provider {
            let known = settings.find_provider(id).with_context(|| {
                let all: Vec<String> = settings.all_providers().into_iter().map(|p| p.id).collect();
                format!("there is no provider called {id}. Choose from: {}", all.join(", "))
            })?;
            settings.provider = Some(known.id);
        }
        for (id, name) in [(OLLAMA, "OLLAMA_URL"), (CUSTOM, "ODOC_API_URL")] {
            settings.addresses.extend(var(name).map(|url| (id.to_string(), url)));
        }
        if let Some(model) = &self.model {
            settings.set_model(Some(model.clone()));
        }
        Ok(())
    }
}

fn piped() -> anyhow::Result<String> {
    let mut text = String::new();
    if !std::io::stdin().is_terminal() {
        std::io::stdin().read_to_string(&mut text).context("the text piped in could not be read")?;
    }
    Ok(text)
}

async fn run(cli: Cli) -> anyhow::Result<()> {
    let mut session = Session::new(cli.overrides)?;
    if let Some(question) = cli.question {
        anyhow::ensure!(cli.command.is_none(), "use either --print or a command");
        let more = piped()?;
        let question = if more.trim().is_empty() { question } else { format!("{question}\n\n{more}") };
        session.load_notes().await?;
        return session.ask(&question).await;
    }
    match cli.command {
        None if std::io::stdin().is_terminal() && std::io::stdout().is_terminal() => session.talk().await,
        None => anyhow::bail!("a conversation needs a terminal. For one question use: odoc -p \"question\""),
        Some(Command::Document { file }) => {
            let text = match file.filter(|f| f.as_os_str() != "-") {
                Some(file) => std::fs::read_to_string(&file).with_context(|| format!("can't read {}", file.display()))?,
                None => piped()?,
            };
            anyhow::ensure!(!text.trim().is_empty(), "there is nothing to document. Name a file, or pipe text in");
            session.document(text).await
        }
        Some(Command::Project { folder, show }) => {
            let folder = folder.unwrap_or(std::env::current_dir()?);
            let text = tools::project::capture(&folder).await?;
            if show {
                print!("{text}");
                return Ok(());
            }
            session.project(&folder, text).await
        }
        Some(Command::Start { folder }) => session.start(&folder.unwrap_or(std::env::current_dir()?)).await,
        Some(Command::Stop { folder, show }) => session.stop(&folder.unwrap_or(std::env::current_dir()?), show).await,
        Some(Command::Notes { query }) => {
            session.load_notes().await?;
            session.list_notes(&query.join(" "));
            Ok(())
        }
        Some(Command::Open { title }) => {
            session.load_notes().await?;
            session.open_note(&title.join(" "))
        }
        Some(Command::Mistakes) => {
            session.load_notes().await?;
            session.list_mistakes();
            Ok(())
        }
        Some(Command::Login { provider }) => session.login(provider.as_deref()).await,
        Some(Command::Models) => {
            for model in session.settings.connect()?.list_models().await? {
                println!("{model}");
            }
            Ok(())
        }
        Some(Command::Vault { folder: Some(folder), .. }) => session.use_vault(std::path::absolute(folder)?).await,
        Some(Command::Vault { folder: None, project }) => {
            if session.settings.vault_path.is_some() {
                session.load_notes().await?;
            }
            session.show_folders(&project.unwrap_or(std::env::current_dir()?));
            Ok(())
        }
        Some(Command::Export) => session.export().await,
        Some(Command::Status) => {
            session.load_notes().await?;
            session.show_status();
            Ok(())
        }
    }
}

/// Lets `odoc notes | head` end quietly, as other tools do. Rust ignores the
/// signal by default and panics on the next line it prints.
fn end_with_the_pipe() {
    #[cfg(unix)]
    // SAFETY: called first thing in `main`, before there are other threads.
    unsafe {
        libc::signal(libc::SIGPIPE, libc::SIG_DFL);
    }
}

fn main() {
    end_with_the_pipe();
    start();
}

#[tokio::main]
async fn start() {
    if let Err(e) = run(Cli::parse()).await {
        // Esc in a question is not an error worth a message.
        if !setup::is_cancelled(&e) {
            eprintln!("{} {e:#}", style::red("error:"));
        }
        std::process::exit(1);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use clap::CommandFactory;

    #[test]
    fn arguments_are_sound() {
        Cli::command().debug_assert();
        let cli = Cli::try_parse_from(["odoc", "document", "a.txt", "--provider", "ollama", "--model", "m"]).unwrap();
        assert!(matches!(cli.command, Some(Command::Document { file: Some(_) })));
        assert_eq!(cli.overrides.model.as_deref(), Some("m"));
        let cli = Cli::try_parse_from(["odoc", "stop", "--show"]).unwrap();
        assert!(matches!(cli.command, Some(Command::Stop { folder: None, show: true })));
        let cli = Cli::try_parse_from(["odoc", "vault", "--project", "."]).unwrap();
        assert!(matches!(cli.command, Some(Command::Vault { folder: None, project: Some(_) })));
        assert!(Cli::try_parse_from(["odoc", "vault", "~/V", "--project", "."]).is_err());
    }

    #[test]
    fn overrides_win_over_settings() {
        let over = Overrides { vault: None, provider: Some("ollama".into()), model: Some("m".into()) };
        let mut s = Settings::default();
        s.set_model(Some("kept".into()));
        over.apply(&mut s, |name| (name == "OLLAMA_URL").then(|| "http://box:1".into())).unwrap();
        assert_eq!((s.provider().id.as_str(), s.model().as_deref()), ("ollama", Some("m")));
        assert_eq!(s.address(&s.provider()), "http://box:1");
        assert_eq!(s.models["gemini"], "kept");

        let wrong = Overrides { provider: Some("nope".into()), ..Overrides::default() };
        assert!(wrong.apply(&mut s, |_| None).unwrap_err().to_string().contains("gemini, ollama"));
    }
}
