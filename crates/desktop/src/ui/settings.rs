use super::clamp::clamp;
use super::widgets::{button, column, folder_field, heading, label, paragraph, row, scroller, segments};
use crate::app::{later, App, Event};
use crate::theme::TEXT_SIZE;
use engine::provider::{Provider, CUSTOM};
use engine::settings::parse_path;
use engine::{keys, Settings};
use gtk::glib::markup_escape_text;
use gtk::prelude::*;
use std::cell::Cell;
use std::path::Path;
use std::rc::Rc;

const SIZES: [(&str, u32); 4] = [("Small", 13), ("Default", TEXT_SIZE), ("Large", 16), ("Larger", 18)];

pub fn set_light(app: &Rc<App>, light: bool) {
    if app.config.borrow().is_light() != light {
        app.update_config(|c| c.theme = Some(if light { "light" } else { "dark" }.into()));
        app.emit(Event::Theme);
    }
}

fn section(title: &str, about: &str) -> gtk::Box {
    let part = column(10);
    part.add_css_class("section");
    let title = label(title, "h2");
    title.set_margin_top(0);
    part.append(&title);
    part.append(&paragraph(about, "muted"));
    part
}

/// A control with its name on the left.
fn setting(name: &str, control: &impl IsA<gtk::Widget>) -> gtk::Box {
    let line = row(12);
    let name = label(name, "item-title");
    name.set_hexpand(true);
    line.append(&name);
    line.append(control);
    line
}

/// Where to get a key, and what happens to what is sent.
pub fn key_hint(provider: &Provider) -> gtk::Label {
    let hint = paragraph("", "muted");
    set_key_hint(&hint, provider);
    hint
}

fn set_key_hint(hint: &gtk::Label, p: &Provider) {
    let mut text = markup_escape_text(&p.about).to_string();
    if !p.key_page.is_empty() {
        let page = markup_escape_text(&p.key_page);
        text.push_str(&format!(" Get a key at <a href=\"https://{page}\">{page}</a>."));
    }
    if p.takes_key() {
        let service = if p.id == CUSTOM { "that server" } else { &p.name };
        text.push_str(&format!(" What you document and ask, with the notes that match, is sent to {}.", markup_escape_text(service)));
    }
    hint.set_markup(&text);
}

pub fn build(app: &Rc<App>) -> gtk::Widget {
    let content = column(0);
    content.add_css_class("page");
    let head = heading("Settings", "Press Enter in a field to save it.");
    head.set_margin_bottom(22);
    content.append(&head);
    content.append(&model_section(app));
    content.append(&appearance_section(app));

    let vault = section("Obsidian vault", "Where your notes are written. Notes already in the old folder stay there.");
    let (vault_field, vault_entry) = folder_field(app, "Vault folder");
    vault.append(&vault_field);
    vault.append(&paragraph("The first time, choose \"Open folder as vault\" in Obsidian and pick this folder.", "muted"));
    let open = button("Open in Obsidian", "secondary");
    open.set_halign(gtk::Align::Start);
    vault.append(&open);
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

    let project = section("Project", "A git project whose recent work you can load on the Document page.");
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

    let page = scroller(&clamp(&content, 680));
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
    page.upcast()
}

fn appearance_section(app: &Rc<App>) -> gtk::Box {
    let part = section("Appearance", "Fonts are the ones installed on this computer.");

    let (modes, buttons) = {
        let app = app.clone();
        let current = usize::from(app.config.borrow().is_light());
        segments(&["Dark", "Light"], current, move |i| set_light(&app, i == 1))
    };
    part.append(&setting("Theme", &modes));
    app.listen(move |app, event| {
        if event == Event::Theme {
            buttons[usize::from(app.config.borrow().is_light())].set_active(true);
        }
    });

    let (sizes, _) = {
        let app = app.clone();
        let size = app.config.borrow().text_size.unwrap_or(TEXT_SIZE);
        let current = SIZES.iter().position(|s| s.1 == size).unwrap_or(usize::MAX);
        segments(&SIZES.map(|s| s.0), current, move |i| {
            app.update_config(|c| c.text_size = Some(SIZES[i].1));
            app.emit(Event::Fonts);
        })
    };
    part.append(&setting("Text size", &sizes));

    let text = font_picker(app, false, |c| &mut c.font);
    part.append(&setting("Text font", &text));
    let code = font_picker(app, true, |c| &mut c.code_font);
    part.append(&setting("Code font", &code));
    part
}

/// Lists the installed fonts, each to search by name.
fn font_picker(app: &Rc<App>, code: bool, field: fn(&mut Settings) -> &mut Option<String>) -> gtk::DropDown {
    let picker = gtk::DropDown::new(
        None::<gtk::StringList>,
        Some(gtk::PropertyExpression::new(gtk::StringObject::static_type(), gtk::Expression::NONE, "string")),
    );
    picker.set_enable_search(true);
    picker.set_search_match_mode(gtk::StringFilterMatchMode::Substring);
    picker.update_property(&[gtk::accessible::Property::Label(if code { "Code font" } else { "Text font" })]);
    let filled = Rc::new(Cell::new(false));
    {
        // Asking for all fonts takes a moment, so only once someone looks.
        let (app, filled) = (app.clone(), filled.clone());
        picker.connect_map(move |picker| {
            if filled.get() {
                return;
            }
            let mut names: Vec<String> = picker
                .pango_context()
                .list_families()
                .iter()
                .filter(|f| !code || f.is_monospace())
                .map(|f| f.name().to_string())
                .filter(|n| !n.starts_with('.'))
                .collect();
            names.sort_by_key(|n| n.to_lowercase());
            names.dedup();
            names.insert(0, "Default".into());
            let current = field(&mut app.config.borrow().clone()).take();
            let at = current.and_then(|c| names.iter().position(|n| *n == c)).unwrap_or(0);
            picker.set_model(Some(&gtk::StringList::new(&names.iter().map(String::as_str).collect::<Vec<_>>())));
            picker.set_selected(at as u32);
            filled.set(true);
        });
    }
    let app = app.clone();
    picker.connect_selected_notify(move |p| {
        if !filled.get() {
            return;
        }
        let Some(name) = p.selected_item().and_downcast::<gtk::StringObject>() else { return };
        let name = (p.selected() != 0).then(|| name.string().to_string());
        app.update_config(|c| *field(c) = name);
        app.emit(Event::Fonts);
    });
    picker
}

/// Where the model runs. The form follows from what the provider says it needs.
fn model_section(app: &Rc<App>) -> gtk::Box {
    let part = section("AI model", "A hosted service, or a model on your own computer or server.");

    let providers = Rc::new(app.config.borrow().all_providers());
    let names: Vec<&str> = providers.iter().map(|p| p.name.as_str()).collect();
    let choice = gtk::DropDown::from_strings(&names);
    choice.update_property(&[gtk::accessible::Property::Label("Provider")]);
    let place = |app: &App| {
        let id = app.config.borrow().provider().id;
        providers.iter().position(|p| p.id == id).unwrap_or(0)
    };
    choice.set_selected(place(app) as u32);
    part.append(&setting("Provider", &choice));

    let address = gtk::Entry::builder().hexpand(true).placeholder_text("https://example.com/v1").build();
    address.update_property(&[gtk::accessible::Property::Label("Server address")]);
    part.append(&address);
    let key = gtk::PasswordEntry::builder().hexpand(true).build();
    key.update_property(&[gtk::accessible::Property::Label("API key")]);
    part.append(&key);
    let about = paragraph("", "muted");
    part.append(&about);

    let connect = button("Connect", "secondary");
    let forget = button("Remove key", "quiet");
    let status = paragraph("", "muted");
    status.set_hexpand(true);
    status.set_valign(gtk::Align::Center);
    let line = row(8);
    line.append(&connect);
    line.append(&forget);
    line.append(&status);
    part.append(&line);

    let show = {
        let (about, address, key, forget) = (about.clone(), address.clone(), key.clone(), forget.clone());
        move |app: &Rc<App>| {
            let config = app.config.borrow();
            let provider = config.provider();
            set_key_hint(&about, &provider);
            address.set_visible(provider.own_address);
            address.set_text(&config.address(&provider));
            key.set_visible(provider.takes_key());
            key.set_text("");
            let has_key = !config.api_key(&provider).is_empty();
            key.set_placeholder_text(Some(match (has_key, provider.needs_key) {
                (true, _) => "Key saved. Type a new one to replace it",
                (false, true) => "Paste your API key",
                (false, false) => "API key, if the server wants one",
            }));
            forget.set_visible(keys::load().contains_key(&provider.id));
        }
    };
    show(app);

    let reconnect = {
        let (app, status) = (app.clone(), status.clone());
        move || {
            status.set_label("Connecting");
            let app = app.clone();
            later(async move { app.refresh_models().await });
        }
    };
    {
        let (app, show, reconnect, providers) = (app.clone(), show.clone(), reconnect.clone(), providers.clone());
        choice.connect_selected_notify(move |c| {
            let Some(p) = providers.get(c.selected() as usize) else { return };
            if app.config.borrow().provider().id != p.id {
                app.update_config(|c| c.provider = Some(p.id.clone()));
                show(&app);
                reconnect();
            }
        });
    }
    let save = {
        let (app, show, reconnect, address, key) = (app.clone(), show.clone(), reconnect.clone(), address.clone(), key.clone());
        move || {
            let provider = app.config.borrow().provider();
            if provider.own_address {
                let typed = address.text().trim().to_string();
                app.update_config(|c| {
                    if typed.is_empty() || typed == provider.url {
                        c.addresses.remove(&provider.id);
                    } else {
                        c.addresses.insert(provider.id.clone(), typed);
                    }
                });
            }
            let typed = key.text();
            if !typed.trim().is_empty() {
                if let Err(e) = keys::save(&provider.id, &typed) {
                    return app.toast(&format!("The key was not saved: {e}"));
                }
            }
            show(&app);
            reconnect();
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
            match keys::save(&app.config.borrow().provider().id, "") {
                Ok(()) => app.toast("Key removed"),
                Err(e) => app.toast(&format!("The key was not removed: {e}")),
            }
            show(&app);
            reconnect();
        });
    }
    app.listen(move |app, event| {
        if event == Event::Models {
            // The provider may have been changed on the command line.
            let id = app.config.borrow().provider().id;
            let at = providers.iter().position(|p| p.id == id).unwrap_or(0) as u32;
            if choice.selected() != at {
                choice.set_selected(at);
                show(app);
            }
            status.set_label(&match &*app.models.borrow() {
                Ok(models) if models.is_empty() => "Connected, but there are no models".into(),
                Ok(models) if models.len() == 1 => "Connected, 1 model".into(),
                Ok(models) => format!("Connected, {} models. Choose one at the top.", models.len()),
                Err(e) => e.clone(),
            });
        }
    });
    part
}
