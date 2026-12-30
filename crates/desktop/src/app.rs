//! State shared by all pages, and the bridge to the async engine.

use agent_core::agent::{Agent, Documented, Progress};
use agent_core::note::Note;
use agent_core::ports::NoteStore;
use engine::Settings;
use gtk::prelude::*;
use gtk::{gio, glib};
use obsidian_store::vault::VaultStore;
use std::cell::{Cell, RefCell};
use std::future::Future;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::OnceLock;
use tokio::runtime::Runtime;
use tokio::task::{AbortHandle, JoinHandle};

fn runtime() -> &'static Runtime {
    static RUNTIME: OnceLock<Runtime> = OnceLock::new();
    RUNTIME.get_or_init(|| Runtime::new().expect("can't start the async runtime"))
}

pub fn spawn<T: Send + 'static>(
    work: impl Future<Output = anyhow::Result<T>> + Send + 'static,
) -> JoinHandle<anyhow::Result<T>> {
    runtime().spawn(work)
}

/// Waits for work started with [`spawn`] without blocking the interface.
pub async fn finish<T>(handle: JoinHandle<anyhow::Result<T>>) -> anyhow::Result<T> {
    match handle.await {
        Ok(result) => result,
        Err(e) if e.is_cancelled() => Err(anyhow::anyhow!("Stopped")),
        Err(e) => Err(e.into()),
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Event {
    Notes,
    Models,
    Busy,
    Theme,
    Fonts,
}

type Listener = Box<dyn Fn(&Rc<App>, Event)>;

pub struct App {
    pub window: gtk::ApplicationWindow,
    pub pages: gtk::Stack,
    pub toasts: gtk::Revealer,
    pub config: RefCell<Settings>,
    pub notes: RefCell<Vec<Note>>,
    /// Models the provider offers, or why it can't be reached.
    pub models: RefCell<Result<Vec<String>, String>>,
    /// Note the library shows.
    pub selected: RefCell<Option<String>>,
    listeners: RefCell<Vec<Listener>>,
    job: RefCell<Option<AbortHandle>>,
    toast_count: Cell<u32>,
    lookup: Cell<u32>,
}

impl App {
    pub fn new(window: gtk::ApplicationWindow) -> Rc<Self> {
        let toasts = gtk::Revealer::builder()
            .transition_type(gtk::RevealerTransitionType::Crossfade)
            .transition_duration(160)
            .halign(gtk::Align::Center)
            .valign(gtk::Align::End)
            .margin_bottom(28)
            .can_target(false)
            .build();
        let pages = gtk::Stack::builder()
            .transition_type(gtk::StackTransitionType::Crossfade)
            .transition_duration(120)
            .hexpand(true)
            .vexpand(true)
            .build();
        Rc::new(Self {
            window,
            pages,
            toasts,
            config: RefCell::new(Settings::load()),
            notes: RefCell::default(),
            models: RefCell::new(Ok(vec![])),
            selected: RefCell::default(),
            listeners: RefCell::default(),
            job: RefCell::default(),
            toast_count: Cell::new(0),
            lookup: Cell::new(0),
        })
    }

    pub fn listen(&self, listener: impl Fn(&Rc<App>, Event) + 'static) {
        self.listeners.borrow_mut().push(Box::new(listener));
    }

    pub fn emit(self: &Rc<Self>, event: Event) {
        for listener in self.listeners.borrow().iter() {
            listener(self, event);
        }
    }

    pub fn update_config(&self, change: impl FnOnce(&mut Settings)) {
        match Settings::update(change) {
            Ok(saved) => *self.config.borrow_mut() = saved,
            Err(e) => self.toast(&format!("Settings were not saved: {e:#}")),
        }
    }

    /// Takes over what the command line changed meanwhile.
    fn read_config(self: &Rc<Self>) {
        let new = Settings::load();
        let old = self.config.replace(new.clone());
        if (&old.font, &old.code_font, old.text_size) != (&new.font, &new.code_font, new.text_size) {
            self.emit(Event::Fonts);
        }
        if old.theme != new.theme {
            self.emit(Event::Theme);
        }
        if old.provider != new.provider || old.addresses != new.addresses {
            let app = self.clone();
            later(async move { app.refresh_models().await });
        } else if old.model() != new.model() {
            self.emit(Event::Models);
        }
    }

    pub fn toast(&self, text: &str) {
        let label = gtk::Label::builder().label(text).wrap(true).max_width_chars(70).css_classes(["toast"]).build();
        self.toasts.set_child(Some(&label));
        self.toasts.set_reveal_child(true);
        let count = self.toast_count.get().wrapping_add(1);
        self.toast_count.set(count);
        let toasts = self.toasts.clone();
        // A newer toast replaces the label, and then this timer has nothing to hide.
        glib::timeout_add_seconds_local_once(5, move || {
            if toasts.child().as_ref() == Some(label.upcast_ref()) {
                toasts.set_reveal_child(false);
            }
        });
    }

    pub fn open_note(self: &Rc<Self>, title: &str) {
        *self.selected.borrow_mut() = Some(title.to_string());
        self.pages.set_visible_child_name("library");
        self.emit(Event::Notes);
    }

    pub fn vault(&self) -> Option<PathBuf> {
        self.config.borrow().vault_path.clone()
    }

    /// The agent for the current settings, or what is missing to have one.
    pub fn agent(&self) -> anyhow::Result<Agent> {
        if let Err(e) = &*self.models.borrow() {
            anyhow::bail!("{e}");
        }
        self.config.borrow().agent()
    }

    /// Sets up the folder as a vault and switches to it.
    pub async fn use_vault(self: &Rc<Self>, path: PathBuf) -> anyhow::Result<()> {
        let store = VaultStore::new(path.clone());
        finish(spawn(async move { store.init().await })).await?;
        self.update_config(|c| c.vault_path = Some(path));
        *self.selected.borrow_mut() = None;
        self.reload().await;
        Ok(())
    }

    /// Reads the vault again, picking up edits made in Obsidian.
    pub async fn reload(self: &Rc<Self>) {
        self.read_config();
        let Some(vault) = self.vault() else { return };
        let store = VaultStore::new(vault.clone());
        match finish(spawn(async move { store.load_notes().await })).await {
            Ok(notes) if self.vault() == Some(vault) => {
                if *self.notes.borrow() != notes {
                    *self.notes.borrow_mut() = notes;
                    self.emit(Event::Notes);
                }
            }
            Ok(_) => {}
            Err(e) => self.toast(&format!("The vault could not be read: {e:#}")),
        }
    }

    pub async fn refresh_models(self: &Rc<Self>) {
        let count = self.lookup.get().wrapping_add(1);
        self.lookup.set(count);
        let client = self.config.borrow().connect();
        let found = match client {
            Ok(client) => finish(spawn(async move { client.list_models().await })).await,
            Err(e) => Err(e),
        };
        if self.lookup.get() != count {
            // The provider was changed meanwhile, and a newer lookup is running.
            return;
        }
        let found = found.map_err(|e| format!("{e:#}"));
        if let Ok(models) = &found {
            let model = self.config.borrow().fitting_model(models);
            if model != self.config.borrow().model() {
                self.update_config(|c| c.set_model(model));
            }
        }
        *self.models.borrow_mut() = found;
        self.emit(Event::Models);
    }

    pub fn is_busy(&self) -> bool {
        self.job.borrow().is_some()
    }

    pub fn stop(&self) {
        if let Some(job) = &*self.job.borrow() {
            job.abort();
        }
    }

    /// Runs one model job at a time; local machines rarely have room for two.
    pub async fn run_job<T: Send + 'static>(
        self: &Rc<Self>,
        work: impl Future<Output = anyhow::Result<T>> + Send + 'static,
    ) -> anyhow::Result<T> {
        anyhow::ensure!(!self.is_busy(), "The agent is still working on something else");
        let handle = spawn(work);
        *self.job.borrow_mut() = Some(handle.abort_handle());
        self.emit(Event::Busy);
        let result = finish(handle).await;
        *self.job.borrow_mut() = None;
        self.emit(Event::Busy);
        result
    }

    /// Documents `source`, and hands each step to `on_step` as it happens.
    pub async fn document(
        self: &Rc<Self>,
        source: String,
        mut on_step: impl FnMut(Progress) + 'static,
    ) -> anyhow::Result<Vec<Documented>> {
        let agent = self.agent()?;
        let (progress, mut told) = tokio::sync::mpsc::unbounded_channel();
        later(async move {
            while let Some(step) = told.recv().await {
                on_step(step);
            }
        });
        let result = self.run_job(async move { agent.document(&source, progress).await }).await;
        // Also after a failure: some notes may have been written.
        self.reload().await;
        result
    }

    pub fn open_in_obsidian(self: &Rc<Self>, relative: &Path) {
        let Some(vault) = self.vault() else { return };
        let path = vault.join(relative);
        let uri = format!("obsidian://open?path={}", glib::Uri::escape_string(&path.to_string_lossy(), None, false));
        let app = self.clone();
        gio::AppInfo::launch_default_for_uri_async(&uri, gio::AppLaunchContext::NONE, gio::Cancellable::NONE, move |r| {
            if r.is_err() {
                app.toast("Obsidian could not be opened. Is it installed?");
            }
        });
    }
}

/// Runs interface work that has to wait for something.
pub fn later(work: impl Future<Output = ()> + 'static) {
    glib::spawn_future_local(work);
}
