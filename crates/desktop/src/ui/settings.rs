use super::widgets::{button, column, folder_field, heading, label, paragraph, row, scroller};
use crate::app::{later, App, Event};
use crate::config::{parse_path, save_key};
use gtk::prelude::*;
use llm_hosted::provider::{CUSTOM, PROVIDERS};
use std::path::Path;
use std::rc::Rc;

pub fn set_light(app: &Rc<App>, light: bool) {
    if app.config.borrow().is_light() != light {
        app.update_config(|c| c.theme = Some(if light { "light" } else { "dark" }.into()));
        app.emit(Event::Theme);
    }
}

fn card(title: &str, about: &str) -> gtk::Box {
    let card = column(10);
    card.add_css_class("card");
    card.append(&label(title, "h2"));
    card.append(&paragraph(about, "muted"));
    card
}

pub fn build(app: &Rc<App>) -> gtk::Widget {
    let content = column(16);
    content.add_css_class("page");
    content.append(&heading("Settings", "Press Enter in a field to save it."));

    // Vault
    let vault = card("Obsidian vault", "Where your notes are written. Notes already in the old folder stay there.");
    let (vault_field, vault_entry) = folder_field(app, "Vault folder");
    vault.append(&vault_field);
    let open = button("Open in Obsidian", "secondary");
    open.set_halign(gtk::Align::Start);
    vault.append(&open);
    vault.append(&paragraph("The first time, choose \"Open folder as vault\" in Obsidian and pick this folder.", "muted"));
    content.append(&vault);
    {
        let app = app.clone();
        open.connect_clicked(move |_| app.open_in_obsidian(Path::new("ODoc Home.md")));
    }
    {
        let app = app.clone();
        vault_entry.connect_activate(move |e| {
            let (app, text) = (app.clone(), e.text());
            later(async move {
                let result = match parse_path(&text) {
                    Ok(path) => app.use_vault(path).await,
                    Err(e) => Err(e),
                };
                match result {
                    Ok(()) => app.toast("Vault ready"),
                    Err(e) => app.toast(&format!("{e:#}")),
                }
            });
        });
    }

    content.append(&model_card(app));

    // Project
    let project = card("Project", "A git project whose recent work you can load on the Document page.");
    let (project_field, project_entry) = folder_field(app, "Project folder");
    project.append(&project_field);
    content.append(&project);
    {
        let app = app.clone();
        project_entry.connect_activate(move |e| match parse_path(&e.text()) {
            Ok(path) if path.is_dir() => {
                app.update_config(|c| c.project_path = Some(path));
                app.toast("Project saved");
            }
            Ok(path) => app.toast(&format!("There is no folder at {}", path.display())),
            Err(e) => app.toast(&format!("{e:#}")),
        });
    }

    // Appearance
    let look = card("Appearance", "Dark brown, or cream.");
    let dark = gtk::ToggleButton::builder().label("Dark").css_classes(["choice"]).build();
    let light = gtk::ToggleButton::builder().label("Light").css_classes(["choice"]).group(&dark).build();
    let line = row(8);
    line.append(&dark);
    line.append(&light);
    look.append(&line);
    content.append(&look);
    let is_light = app.config.borrow().is_light();
    light.set_active(is_light);
    dark.set_active(!is_light);
    {
        let app = app.clone();
        light.connect_toggled(move |b| set_light(&app, b.is_active()));
    }

    let page = scroller(&content);
    {
        // Show what is saved, not what was typed and left.
        let app = app.clone();
        page.connect_map(move |_| {
            let text = |p: &Option<std::path::PathBuf>| p.as_ref().map(|p| p.display().to_string()).unwrap_or_default();
            let config = app.config.borrow();
            vault_entry.set_text(&text(&config.vault_path));
            project_entry.set_text(&text(&config.project_path));
        });
    }
    app.listen(move |app, event| {
        if event == Event::Theme {
            let is_light = app.config.borrow().is_light();
            light.set_active(is_light);
            dark.set_active(!is_light);
        }
    });
    page.upcast()
}

/// Where the model runs: on this computer, or at a hosted provider.
fn model_card(app: &Rc<App>) -> gtk::Box {
    let card = card("AI model", "Run a model on this computer, or use a hosted one with an API key.");

    let mut names = vec!["On this computer (Ollama)"];
    names.extend(PROVIDERS.iter().map(|p| p.name));
    let choice = gtk::DropDown::from_strings(&names);
    choice.set_halign(gtk::Align::Start);
    choice.update_property(&[gtk::accessible::Property::Label("Where the model runs")]);
    let current = app.provider().and_then(|p| PROVIDERS.iter().position(|q| q == p));
    choice.set_selected(current.map_or(0, |i| i as u32 + 1));
    card.append(&choice);

    let about = paragraph("", "muted");
    card.append(&about);

    let address = gtk::Entry::builder().hexpand(true).build();
    address.update_property(&[gtk::accessible::Property::Label("Server address")]);
    card.append(&address);

    let key = gtk::PasswordEntry::builder().hexpand(true).show_peek_icon(false).build();
    key.update_property(&[gtk::accessible::Property::Label("API key")]);
    card.append(&key);

    let connect = button("Connect", "secondary");
    let forget = button("Remove key", "quiet");
    let line = row(8);
    line.append(&connect);
    line.append(&forget);
    card.append(&line);
    let status = paragraph("", "muted");
    card.append(&status);

    let show = {
        let (about, address, key, forget) = (about.clone(), address.clone(), key.clone(), forget.clone());
        move |app: &Rc<App>| {
            let provider = app.provider();
            about.set_label(&match provider {
                None => "What you document and ask goes to this address and nowhere else.".into(),
                Some(p) => {
                    let get = if p.key_page.is_empty() { String::new() } else { format!(" Get a key at {}.", p.key_page) };
                    let service = if p.id == CUSTOM { "that server" } else { p.name };
                    format!("{}{get} What you document and ask, with the notes that match, is sent to {service}.", p.about)
                }
            });
            let custom = provider.is_some_and(|p| p.id == CUSTOM);
            address.set_visible(provider.is_none() || custom);
            address.set_placeholder_text(custom.then_some("https://example.com/v1"));
            address.set_text(&if custom { app.config.borrow().custom_url.clone().unwrap_or_default() } else { app.ollama_url() });
            let has_key = provider.is_some_and(|p| !app.api_key(p).is_empty());
            key.set_visible(provider.is_some());
            key.set_text("");
            key.set_placeholder_text(Some(if has_key { "Key saved. Type a new one to replace it" } else { "Paste your API key" }));
            forget.set_visible(provider.is_some_and(|p| crate::config::load_keys().contains_key(p.id)));
        }
    };
    show(app);

    let reconnect = |app: &Rc<App>| {
        let app = app.clone();
        later(async move { app.refresh_models().await });
    };
    {
        let (app, show, status) = (app.clone(), show.clone(), status.clone());
        choice.connect_selected_notify(move |c| {
            let id = (c.selected() as usize).checked_sub(1).and_then(|i| PROVIDERS.get(i)).map(|p| p.id.to_string());
            app.update_config(|c| c.provider = id);
            show(&app);
            status.set_label("Connecting");
            reconnect(&app);
        });
    }
    let save = {
        let (app, show, address, key, status) = (app.clone(), show.clone(), address.clone(), key.clone(), status.clone());
        move || {
            let text = Some(address.text().trim().to_string()).filter(|t| !t.is_empty());
            match app.provider() {
                None => app.update_config(|c| c.ollama_url = text),
                Some(p) => {
                    if p.id == CUSTOM {
                        app.update_config(|c| c.custom_url = text);
                    }
                    let typed = key.text().trim().to_string();
                    if !typed.is_empty() {
                        if let Err(e) = save_key(p.id, &typed) {
                            return app.toast(&format!("The key was not saved: {e}"));
                        }
                    }
                }
            }
            show(&app);
            status.set_label("Connecting");
            reconnect(&app);
        }
    };
    {
        let save = save.clone();
        address.connect_activate(move |_| save());
    }
    {
        let save = save.clone();
        key.connect_activate(move |_| save());
    }
    connect.connect_clicked(move |_| save());
    {
        let (app, show) = (app.clone(), show.clone());
        forget.connect_clicked(move |_| {
            let Some(p) = app.provider() else { return };
            match save_key(p.id, "") {
                Ok(()) => app.toast("Key removed"),
                Err(e) => app.toast(&format!("The key was not removed: {e}")),
            }
            show(&app);
            reconnect(&app);
        });
    }
    app.listen(move |app, event| {
        if event == Event::Models {
            status.set_label(&match &*app.models.borrow() {
                Ok(models) if models.is_empty() && app.provider().is_none() => {
                    "Connected. Get a model with: ollama pull qwen3:4b".into()
                }
                Ok(models) if models.len() == 1 => "Connected, 1 model available".into(),
                Ok(models) => format!("Connected, {} models available. Choose one at the top.", models.len()),
                Err(e) => e.clone(),
            });
        }
    });
    card
}
