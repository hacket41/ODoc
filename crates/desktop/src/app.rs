//! State shared by all pages, and the bridge to the async engine.

use crate::config::{load_keys, AppConfig};
use agent_core::agent::{Agent, Documented};
use agent_core::note::Note;
use agent_core::ports::{LlmClient, NoteStore};
use gtk::prelude::*;
use gtk::{gio, glib};
use llm_hosted::client::HostedClient;
use llm_hosted::provider::{self, Provider};
use llm_ollama::client::{OllamaClient, DEFAULT_URL};
use obsidian_store::vault::VaultStore;
use std::cell::{Cell, RefCell};
use std::future::Future;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::{Arc, OnceLock};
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
}

type Listener = Box<dyn Fn(&Rc<App>, Event)>;

pub struct App {
    pub window: gtk::ApplicationWindow,
    pub pages: gtk::Stack,
    pub toasts: gtk::Revealer,
    pub config: RefCell<AppConfig>,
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
            .transition_type(gtk::RevealerTransitionType::SlideUp)
            .halign(gtk::Align::Center)
            .valign(gtk::Align::End)
            .margin_bottom(28)
            .can_target(false)
            .build();
        let pages = gtk::Stack::builder()
            .transition_type(gtk::StackTransitionType::Crossfade)
            .transition_duration(140)
            .hexpand(true)
            .vexpand(true)
            .build();
        Rc::new(Self {
            window,
            pages,
            toasts,
            config: RefCell::new(AppConfig::load()),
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

    pub fn update_config(&self, change: impl FnOnce(&mut AppConfig)) {
        change(&mut self.config.borrow_mut());
        let saved = self.config.borrow().save();
        if let Err(e) = saved {
            self.toast(&format!("Settings were not saved: {e}"));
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

    pub fn ollama_url(&self) -> String {
        self.config.borrow().ollama_url.clone().unwrap_or_else(|| DEFAULT_URL.into())
    }

    /// The hosted provider in use, or none for Ollama.
    pub fn provider(&self) -> Option<&'static Provider> {
        self.config.borrow().provider.as_deref().and_then(provider::find)
    }

    pub fn provider_name(&self) -> &'static str {
        self.provider().map_or("Ollama", |p| p.name)
    }

    /// The saved key, or else the one in the environment.
    pub fn api_key(&self, provider: &Provider) -> String {
        load_keys().remove(provider.id).or_else(|| std::env::var(provider.key_env).ok()).unwrap_or_default()
    }

    fn client(&self) -> anyhow::Result<Arc<dyn LlmClient>> {
        let Some(provider) = self.provider() else { return Ok(Arc::new(OllamaClient::new(self.ollama_url()))) };
        let url = self.config.borrow().custom_url.clone().unwrap_or_default();
        Ok(Arc::new(HostedClient::new(provider, &url, &self.api_key(provider))?))
    }

    pub fn model(&self) -> Option<String> {
        let config = self.config.borrow();
        match &config.provider {
            Some(id) => config.hosted_models.get(id).cloned(),
            None => config.model.clone(),
        }
    }

    pub fn set_model(&self, model: Option<String>) {
        self.update_config(|c| match (c.provider.clone(), model) {
            (None, model) => c.model = model,
            (Some(id), Some(model)) => drop(c.hosted_models.insert(id, model)),
            (Some(id), None) => drop(c.hosted_models.remove(&id)),
        });
    }

    /// The agent for the current settings, or what is missing to have one.
    pub fn agent(&self) -> anyhow::Result<Agent> {
        let vault = self.vault().ok_or_else(|| anyhow::anyhow!("Choose a vault folder first"))?;
        if let Err(e) = &*self.models.borrow() {
            anyhow::bail!("{e}");
        }
        let model = self.model().ok_or_else(|| match self.provider() {
            None => anyhow::anyhow!("Ollama has no models yet. Get one with: ollama pull qwen3:4b"),
            Some(p) => anyhow::anyhow!("{} offers no models with this key", p.name),
        })?;
        Ok(Agent::new(self.client()?, Arc::new(VaultStore::new(vault)), model))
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
        let found = match self.client() {
            Ok(client) => finish(spawn(async move { client.list_models().await })).await,
            Err(e) => Err(e),
        };
        if self.lookup.get() != count {
            // The provider was changed meanwhile, and a newer lookup is running.
            return;
        }
        let found = found.map_err(|e| e.to_string());
        if let Ok(models) = &found {
            if !self.model().is_some_and(|m| models.contains(&m)) {
                self.set_model(match self.provider() {
                    Some(p) => p.first_model(models),
                    None => models.first().cloned(),
                });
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

    pub async fn document(self: &Rc<Self>, source: String) -> anyhow::Result<Vec<Documented>> {
        let agent = self.agent()?;
        let result = self.run_job(async move { agent.document(&source).await }).await;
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
