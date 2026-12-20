use super::widgets::{button, column, folder_field, heading, label, paragraph, row, scroller};
use crate::app::{later, App, Event};
use crate::config::parse_path;
use gtk::prelude::*;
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

    // Ollama
    let ollama = card("Ollama", "Address of your Ollama server. Session material is sent there and nowhere else.");
    let url = gtk::Entry::builder().hexpand(true).text(app.ollama_url()).build();
    url.update_property(&[gtk::accessible::Property::Label("Ollama address")]);
    let connect = button("Connect", "secondary");
    let line = row(8);
    line.append(&url);
    line.append(&connect);
    ollama.append(&line);
    let status = paragraph("", "muted");
    ollama.append(&status);
    content.append(&ollama);
    {
        let app = app.clone();
        url.connect_activate(move |e| {
            let text = e.text().trim().to_string();
            app.update_config(|c| c.ollama_url = Some(text).filter(|t| !t.is_empty()));
            let app = app.clone();
            later(async move { app.refresh_models().await });
        });
        connect.connect_clicked(move |_| url.emit_activate());
    }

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
    app.listen(move |app, event| match event {
        Event::Models => status.set_label(&match &*app.models.borrow() {
            Ok(models) if models.is_empty() => "Connected. Get a model with: ollama pull qwen3:8b".into(),
            Ok(models) => format!("Connected, {} available", if models.len() == 1 { "1 model".into() } else { format!("{} models", models.len()) }),
            Err(e) => e.clone(),
        }),
        Event::Theme => {
            let is_light = app.config.borrow().is_light();
            light.set_active(is_light);
            dark.set_active(!is_light);
        }
        _ => {}
    });
    page.upcast()
}
