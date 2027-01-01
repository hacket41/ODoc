//! A conversation, and the actions that commands and arguments share.

use crate::answer::{steps, wait, watch, Outcome, Step};
use crate::commands::{self, save};
use crate::editor::{self, Mark, Shared};
use crate::render::Markdown;
use crate::setup;
use crate::banner;
use crate::style::{bold, colors, dim, kind, kind_name, paint, red};
use crate::Overrides;
use agent_core::agent::{Documented, Progress};
use agent_core::memory::WorkingMemory;
use agent_core::note::{Note, NoteKind};
use agent_core::plain::plain;
use agent_core::ports::{NoteStore, Role};
use anyhow::Context;
use engine::Settings;
use obsidian_store::vault::VaultStore;
use reedline::Signal;
use std::io::{self, IsTerminal, Write};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use tokio::sync::mpsc::unbounded_channel;

pub struct Session {
    pub settings: Settings,
    pub overrides: Overrides,
    notes: Vec<Note>,
    memory: WorkingMemory,
    shared: Arc<Mutex<Shared>>,
}

fn interactive() -> bool {
    io::stdin().is_terminal() && io::stdout().is_terminal()
}

/// A note that was just written: its kind, title, whether it is new, and its
/// file in the vault on the line below.
fn written(entry: &Documented) -> String {
    let n = &entry.note;
    let state = match (entry.repeated, n.occurrences) {
        (false, _) => "new".into(),
        (true, 1) => "known already".to_string(),
        (true, times) => format!("seen {times} times"),
    };
    format!("  {} {}  {}\n  {:<8} {}", kind(n.kind, &format!("{:<8}", kind_name(n.kind))), n.title, dim(&state), "", dim(&entry.file))
}

fn count(n: usize, what: &str) -> String {
    format!("{n} {what}{}", if n == 1 { "" } else { "s" })
}

impl Session {
    pub fn new(overrides: Overrides) -> anyhow::Result<Self> {
        let settings = overrides.load()?;
        Ok(Self { settings, overrides, notes: vec![], memory: WorkingMemory::default(), shared: Arc::default() })
    }

    fn store(&self) -> anyhow::Result<VaultStore> {
        let vault = self.settings.vault_path.clone();
        Ok(VaultStore::new(vault.context("no vault is chosen yet. Run odoc once, or add --vault <folder>")?))
    }

    pub async fn load_notes(&mut self) -> anyhow::Result<()> {
        self.notes = self.store()?.load_notes().await?;
        Ok(())
    }

    // Settings

    pub async fn use_vault(&mut self, path: PathBuf) -> anyhow::Result<()> {
        VaultStore::new(&path).init().await?;
        self.overrides.vault = None;
        save(self, |s| s.vault_path = Some(path.clone()))?;
        self.load_notes().await?;
        println!("  Vault: {}, {}", path.display(), count(self.notes.len(), "note"));
        Ok(())
    }

    /// Where notes go: the vault, and the folder that a session in `project`
    /// begun today is filed under, with how many notes that project has.
    pub fn show_folders(&self, project: &Path) {
        let Some(vault) = &self.settings.vault_path else {
            println!("  {}", dim("No vault is chosen yet. /vault or odoc vault <folder> chooses one."));
            return;
        };
        let name = tools::project::name(project);
        let month = vault.join(obsidian_store::layout::month_folder(Some(&name), &agent_core::note::today()));
        let mine = obsidian_store::layout::project_folder(Some(&name));
        let prefix = format!("{}/", mine.to_string_lossy());
        let notes = self.notes.iter().filter(|n| n.file.as_deref().is_some_and(|f| f.starts_with(&prefix))).count();
        for (label, value) in [
            ("Vault", vault.display().to_string()),
            ("Project", name),
            ("Notes go", month.display().to_string()),
            ("Already", count(notes, "note")),
        ] {
            println!("  {}{value}", dim(&format!("{label:<10}")));
        }
    }

    pub async fn login(&mut self, provider: Option<&str>) -> anyhow::Result<()> {
        anyhow::ensure!(interactive(), "this needs a terminal. In scripts, set the key in the environment instead");
        let provider = match provider {
            Some(id) => self.settings.find_provider(id).with_context(|| format!("there is no provider called {id}"))?,
            None => match setup::choose_provider(&self.settings)? {
                Some(provider) => provider,
                None => return Ok(()),
            },
        };
        setup::ask_access(&self.settings, &provider)?;
        (self.overrides.provider, self.overrides.model) = (None, None);
        save(self, |s| s.provider = Some(provider.id.clone()))?;
        self.check_model().await
    }

    /// Asks the provider for its models and makes sure one of them is chosen.
    async fn check_model(&mut self) -> anyhow::Result<()> {
        let client = self.settings.connect()?;
        let Some(models) = wait("Connecting", async move { client.list_models().await }).await? else { return Ok(()) };
        let name = self.settings.provider().name;
        let model = self.settings.fitting_model(&models).with_context(|| format!("{name} has no models"))?;
        if self.settings.model().as_ref() != Some(&model) {
            save(self, |s| s.set_model(Some(model.clone())))?;
        }
        println!("  Connected to {name}, using {}. {}", bold(&model), dim("/model shows the others."));
        Ok(())
    }

    pub async fn choose_model(&mut self, name: &str) -> anyhow::Result<()> {
        let client = self.settings.connect()?;
        let Some(models) = wait("Asking for models", async move { client.list_models().await }).await? else { return Ok(()) };
        let model = if name.is_empty() {
            anyhow::ensure!(!models.is_empty(), "{} has no models", self.settings.provider().name);
            let current = self.settings.model().and_then(|m| models.iter().position(|x| *x == m)).unwrap_or(0);
            match setup::choose("Model", models.clone(), current)? {
                Some(i) => models[i].clone(),
                None => return Ok(()),
            }
        } else {
            anyhow::ensure!(models.iter().any(|m| m == name), "{} has no model called {name}", self.settings.provider().name);
            name.to_string()
        };
        self.overrides.model = None;
        // The provider may be this run's only; its model is saved under it.
        let id = self.settings.provider().id;
        save(self, |s| drop(s.models.insert(id, model.clone())))?;
        println!("  Using {}", bold(&model));
        Ok(())
    }

    pub fn show_status(&self) {
        let provider = self.settings.provider();
        let vault = self.settings.vault_path.as_ref().map_or("none".into(), |v| v.display().to_string());
        let key = if !provider.takes_key() {
            "not needed"
        } else if self.settings.api_key(&provider).is_empty() {
            "none"
        } else {
            "saved"
        };
        for (name, value) in [
            ("Provider", provider.name.clone()),
            ("Address", self.settings.address(&provider)),
            ("Model", self.settings.model().unwrap_or("none".into())),
            ("API key", key.into()),
            ("Vault", vault),
            ("Notes", self.notes.len().to_string()),
        ] {
            println!("  {}{value}", dim(&format!("{name:<10}")));
        }
    }

    // Notes

    pub fn list_notes(&self, query: &str) {
        let query = query.to_lowercase();
        let words: Vec<&str> = query.split_whitespace().collect();
        let fits = |n: &&Note| {
            let text = format!("{} {} {}", n.title, n.tags.join(" "), n.content).to_lowercase();
            words.iter().all(|w| text.contains(w))
        };
        let found: Vec<&Note> = self.notes.iter().filter(fits).collect();
        // Nobody reads further on a screen; a pipe gets everything.
        let limit = if io::stdout().is_terminal() { 30 } else { usize::MAX };
        for n in found.iter().take(limit) {
            println!("  {} {}", kind(n.kind, &format!("{:<8}", kind_name(n.kind))), n.title);
        }
        match found.len() {
            0 if self.notes.is_empty() => println!("  {}", dim("No notes yet.")),
            0 => println!("  {}", dim("No note matches.")),
            n if n > limit => println!("  {}", dim(&format!("and {} more. Add words to narrow it down.", n - limit))),
            _ => {}
        }
    }

    pub fn list_mistakes(&self) {
        let mut errors: Vec<&Note> = self.notes.iter().filter(|n| n.kind == NoteKind::Error).collect();
        errors.sort_by(|a, b| b.occurrences.cmp(&a.occurrences).then_with(|| a.title.cmp(&b.title)));
        if errors.is_empty() {
            println!("  {}", dim("No mistakes on record yet."));
        }
        for n in errors {
            println!("  {} {}", dim(&format!("{:>3}x", n.occurrences)), n.title);
        }
    }

    pub fn open_note(&self, title: &str) -> anyhow::Result<()> {
        let title = title.trim().trim_matches(['[', ']']).to_lowercase();
        let exact = self.notes.iter().find(|n| n.title.to_lowercase() == title);
        let note = match exact {
            Some(note) => note,
            None => {
                let close: Vec<&Note> = self.notes.iter().filter(|n| n.title.to_lowercase().contains(&title)).collect();
                match close[..] {
                    [one] => one,
                    [] => anyhow::bail!("there is no note called {title}"),
                    _ => {
                        let titles: Vec<&str> = close.iter().map(|n| n.title.as_str()).take(8).collect();
                        anyhow::bail!("more than one note fits: {}", titles.join("; "))
                    }
                }
            }
        };
        let times = if note.occurrences > 1 { format!(", seen {} times", note.occurrences) } else { String::new() };
        println!("  {}", bold(&note.title));
        println!("  {}\n", dim(&format!("{}, {}{times}", note.kind.folder(), note.created)));
        self.print_markdown(&note.content)?;
        if !note.links.is_empty() {
            println!("\n  {}", dim(&format!("Related: {}", note.links.join("; "))));
        }
        Ok(())
    }

    fn print_markdown(&self, text: &str) -> io::Result<()> {
        if !io::stdout().is_terminal() {
            println!("{text}");
            return Ok(());
        }
        let width = crossterm::terminal::size().map_or(80, |(w, _)| usize::from(w));
        let mut page = Markdown::new(io::stdout(), width.saturating_sub(1), colors());
        page.push(text)?;
        page.finish()
    }

    pub async fn export(&self) -> anyhow::Result<()> {
        let (path, n) = self.store()?.export_training().await?;
        println!("  {} saved to {}", count(n, "example"), path.display());
        Ok(())
    }

    // Documenting

    pub async fn document(&mut self, source: String) -> anyhow::Result<()> {
        self.write_notes(source).await.map(drop)
    }

    /// True when the notes were written, false when stopped. Each note is
    /// shown as it is written.
    async fn write_notes(&mut self, source: String) -> anyhow::Result<bool> {
        self.store()?.init().await?;
        self.ready().await?;
        let agent = self.settings.agent()?;
        let (progress, mut told) = unbounded_channel();
        let work = async move { agent.document(&source, progress).await };
        let saved = if interactive() {
            let (lines, shown) = unbounded_channel();
            tokio::spawn(async move {
                while let Some(step) = told.recv().await {
                    let step = match step {
                        Progress::Reading => Step::Doing("Reading the session".into()),
                        Progress::Writing(n) => Step::Doing(format!("Writing {}", count(n, "note"))),
                        Progress::Wrote(entry) => Step::Line(written(&entry)),
                        Progress::Indexing => Step::Doing("Updating the indexes and the mind map".into()),
                    };
                    if lines.send(step).is_err() {
                        break;
                    }
                }
            });
            steps("Reading the session".into(), shown, work).await
        } else {
            let printer = tokio::spawn(async move {
                while let Some(step) = told.recv().await {
                    if let Progress::Wrote(entry) = step {
                        println!("{}", written(&entry));
                    }
                }
            });
            let saved = work.await;
            let _ = printer.await;
            saved.map(Some)
        };
        // Also after a stop or a failure: some notes may have been written.
        self.load_notes().await?;
        match saved? {
            Some(saved) => {
                self.show_saved(&saved);
                Ok(true)
            }
            None => {
                println!("  {}", dim("Stopped."));
                Ok(false)
            }
        }
    }

    /// The notes were listed as they were written; this says where they are.
    fn show_saved(&self, saved: &[Documented]) {
        // The session's folder: the summary's, above its category folder.
        let summary = saved.iter().find(|d| d.note.kind == NoteKind::Summary && !d.repeated);
        if let (Some(summary), Some(vault)) = (summary, &self.settings.vault_path) {
            let file = vault.join(&summary.file);
            if let Some(folder) = file.parent().and_then(Path::parent) {
                println!("  {}", dim(&format!("Saved in {}", folder.display())));
            }
        }
    }

    /// Shows what would be sent before it is: a diff can hold anything.
    pub async fn project(&mut self, folder: &Path, text: String) -> anyhow::Result<()> {
        if text.trim().is_empty() {
            println!("  {}", dim("Nothing has changed in the last day."));
            return Ok(());
        }
        self.send_work(folder, text).await.map(drop)
    }

    /// Asks first in a terminal. True when notes were written.
    async fn send_work(&mut self, folder: &Path, text: String) -> anyhow::Result<bool> {
        if interactive() {
            let name = tools::project::name(folder);
            let title = format!("Send {} of work on {name} to {}?", count(text.lines().count(), "line"), self.settings.provider().name);
            loop {
                match setup::choose(&title, vec!["Yes".into(), "Read it first".into(), "No".into()], 0)? {
                    Some(0) => break,
                    Some(1) => println!("{}", text.replace(|c: char| c.is_control() && c != '\n' && c != '\t', "")),
                    _ => return Ok(false),
                }
            }
        }
        self.write_notes(text).await
    }

    /// Begins a coding session in a git project; [`Session::stop`] documents it.
    pub async fn start(&mut self, folder: &Path) -> anyhow::Result<()> {
        let name = tools::project::name(folder);
        if let Some(session) = tools::project::running(folder).await? {
            let age = tools::project::duration(session.age());
            println!("  A session on {} has been running for {age}. {}", bold(&name), dim("Stop it to document it."));
            return Ok(());
        }
        tools::project::start(folder).await?;
        println!("  Documenting {} from now.", bold(&name));
        println!("  {}", dim("Code as usual. When you are done, /stop in odoc, or odoc stop, turns the work into notes."));
        Ok(())
    }

    /// Documents the work since the session began, and closes it once notes
    /// are written. `show` prints the material and sends nothing.
    pub async fn stop(&mut self, folder: &Path, show: bool) -> anyhow::Result<()> {
        let name = tools::project::name(folder);
        let session = tools::project::running(folder)
            .await?
            .with_context(|| format!("no session is running on {name}. Begin one with odoc start, or /start"))?;
        let text = tools::project::capture_session(folder, &session).await?;
        if show {
            print!("{text}");
            return Ok(());
        }
        if text.trim().is_empty() {
            tools::project::end(folder).await?;
            println!("  Nothing has changed on {} since the session began. It is closed.", bold(&name));
            return Ok(());
        }
        if self.send_work(folder, text).await? {
            tools::project::end(folder).await?;
            println!("  {}", dim(&format!("The session on {name} is closed.")));
        } else {
            println!("  {}", dim("The session keeps running. Stop it again to document it."));
        }
        Ok(())
    }

    pub async fn save_talk(&mut self) -> anyhow::Result<()> {
        anyhow::ensure!(!self.memory.turns.is_empty(), "there is no conversation to save yet");
        self.document(self.memory.as_transcript()).await
    }

    // Conversation

    /// Makes sure a model is chosen, for whoever never opened a conversation.
    async fn ready(&mut self) -> anyhow::Result<()> {
        if self.settings.model().is_none() {
            let models = self.settings.connect()?.list_models().await?;
            let model = self.settings.fitting_model(&models);
            self.settings.set_model(model);
        }
        Ok(())
    }

    /// Answers one question. Only the answer goes to standard output when that
    /// is a file or a pipe.
    pub async fn ask(&mut self, question: &str) -> anyhow::Result<()> {
        self.ready().await?;
        let (files, problems) = tools::files::attached(question, &std::env::current_dir()?);
        for problem in problems {
            eprintln!("{} {problem}", dim("note:"));
        }
        let mut content = question.to_string();
        for f in &files {
            if interactive() {
                println!("  {}", dim(&format!("Read {}, {}", f.name, count(f.text.lines().count(), "line"))));
            }
            content.push_str(&format!("\n\n<file path=\"{}\">\n{}\n</file>", f.name, f.text));
        }

        let agent = self.settings.agent()?;
        let remembered: Vec<Note> = agent.remembered(&self.notes, question).into_iter().cloned().collect();
        if interactive() && !remembered.is_empty() {
            let titles: Vec<String> = remembered.iter().take(4).map(|n| n.title.clone()).collect();
            println!("  {}\n", dim(&format!("From your vault: {}", titles.join("; "))));
        }
        self.memory.push(Role::User, content);
        let turns = self.memory.turns.clone();
        let (tx, rx) = unbounded_channel();
        let work = async move { agent.chat(&turns, &remembered, tx).await };

        let reply = if interactive() {
            watch("Thinking", rx, work).await
        } else {
            work.await.map(Outcome::Done)
        };
        match reply {
            Ok(Outcome::Done(reply)) => {
                let reply = plain(&reply);
                if !interactive() {
                    println!("{reply}");
                }
                self.memory.push(Role::Assistant, reply);
                Ok(())
            }
            Ok(Outcome::Stopped(part)) => {
                println!("  {}", dim("Stopped."));
                if part.trim().is_empty() {
                    self.memory.turns.pop();
                } else {
                    self.memory.push(Role::Assistant, plain(&part));
                }
                Ok(())
            }
            Err(e) => {
                // Without an answer the question must not stay in the conversation.
                self.memory.turns.pop();
                Err(e)
            }
        }
    }

    pub fn start_again(&mut self) {
        self.memory = WorkingMemory::default();
        print!("\x1b[2J\x1b[3J\x1b[H");
        self.greet();
    }

    fn greet(&self) {
        let hint = dim("Ask about your code. / lists commands, @ adds a file.");
        let width = crossterm::terminal::size().map_or(80, |(w, _)| usize::from(w));
        let letters = banner::letters(width);
        if letters.is_empty() {
            println!("\n  {}  {hint}\n", bold("ODoc"));
            return;
        }
        println!();
        for line in letters {
            println!("{}", paint("36", &line));
        }
        println!("\n  {}  {hint}\n", dim(concat!("v", env!("CARGO_PKG_VERSION"))));
    }

    fn update_editor(&self) {
        let Ok(mut shared) = self.shared.lock() else { return };
        let model = self.settings.model().unwrap_or_else(|| "no model, see /login".into());
        let vault = self.settings.vault_path.as_ref().and_then(|v| v.file_name()).unwrap_or_default().to_string_lossy();
        shared.status = format!("{model} | {} in {vault}", count(self.notes.len(), "note"));
        shared.titles = self.notes.iter().map(|n| n.title.clone()).collect();
    }

    /// First start: a vault, then a model.
    async fn prepare(&mut self) -> anyhow::Result<()> {
        if self.settings.vault_path.is_none() {
            println!("  {}\n", dim("First, where your notes go."));
            let path = setup::ask_vault()?;
            self.use_vault(path).await?;
        } else {
            self.load_notes().await?;
        }
        let provider = self.settings.provider();
        if provider.needs_key && self.settings.api_key(&provider).is_empty() {
            println!("\n  {}\n", dim("Now a model. Google Gemini has a free tier; Ollama runs on this computer."));
            return self.login(None).await;
        }
        if self.settings.model().is_none() {
            return self.check_model().await;
        }
        Ok(())
    }

    pub async fn talk(&mut self) -> anyhow::Result<()> {
        self.greet();
        if let Err(e) = self.prepare().await {
            if self.settings.vault_path.is_none() {
                return Err(e);
            }
            // The notes can be read without a model.
            if !setup::is_cancelled(&e) {
                println!("  {} {e:#}", red("error:"));
            }
        }
        let mut editor = editor::build(self.shared.clone())?;
        let mut leaving = false;
        loop {
            self.update_editor();
            println!();
            // Reading a key blocks, so it has a thread of its own.
            let read = tokio::task::spawn_blocking(move || {
                let line = editor.read_line(&Mark);
                (editor, line)
            });
            let (back, line) = read.await?;
            editor = back;
            let line = match line? {
                Signal::Success(line) => line.trim().to_string(),
                Signal::CtrlC(typed) => {
                    if leaving && typed.is_empty() {
                        break;
                    }
                    leaving = typed.is_empty();
                    if leaving {
                        println!("  {}", dim("Ctrl+C again to leave."));
                    }
                    continue;
                }
                _ => break,
            };
            leaving = false;
            if line.is_empty() {
                continue;
            }
            println!();
            let result = match line.strip_prefix('/') {
                Some(command) => match commands::run(self, command).await {
                    Ok(true) => Ok(()),
                    Ok(false) => break,
                    Err(e) => Err(e),
                },
                None => self.ask(&line).await,
            };
            if let Err(e) = result {
                if !setup::is_cancelled(&e) {
                    println!("  {} {e:#}", red("error:"));
                }
            }
            io::stdout().flush()?;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_written_note_shows_its_title_state_and_file() {
        let mut note = Note::new(NoteKind::Error, "Off by one", "x");
        note.occurrences = 3;
        let file = "Projects/demo/2026-12/2026-12-24 Fixed it/Coding Errors/Off by one.md";
        let line = written(&Documented { note, repeated: true, file: file.into() });
        let (top, below) = line.split_once('\n').unwrap();
        assert!(top.contains("Off by one") && top.contains("seen 3 times"), "{top}");
        assert!(below.contains(file), "{below}");
    }
}
