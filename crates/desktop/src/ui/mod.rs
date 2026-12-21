mod chat;
mod clamp;
mod document;
mod library;
mod markdown;
mod mindmap;
mod settings;
mod training;
mod welcome;
mod widgets;

#[cfg(test)]
mod screens;

use crate::app::{later, App, Event};
use crate::theme;
use gtk::glib;
use gtk::prelude::*;
use std::cell::Cell;
use std::rc::Rc;
use widgets::{column, label, row};

const PAGES: [(&str, &str); 6] = [
    ("chat", "Chat"),
    ("document", "Document"),
    ("library", "Library"),
    ("mindmap", "Mind map"),
    ("training", "Mistakes"),
    ("settings", "Settings"),
];

pub fn build(gtk_app: &gtk::Application) -> Rc<App> {
    let window = gtk::ApplicationWindow::builder()
        .application(gtk_app)
        .title("ODoc")
        .default_width(1280)
        .default_height(820)
        .build();
    let app = App::new(window.clone());

    let theme = theme::Theme::install();
    theme.apply_colors(app.config.borrow().is_light());
    theme.apply_fonts(&app.config.borrow());
    app.listen(move |app, event| match event {
        Event::Theme => theme.apply_colors(app.config.borrow().is_light()),
        Event::Fonts => theme.apply_fonts(&app.config.borrow()),
        _ => {}
    });

    let pages = &app.pages;
    pages.add_named(&welcome::build(&app), Some("welcome"));
    pages.add_named(&chat::build(&app), Some("chat"));
    pages.add_named(&document::build(&app), Some("document"));
    pages.add_named(&library::build(&app), Some("library"));
    pages.add_named(&mindmap::build(&app), Some("mindmap"));
    pages.add_named(&training::build(&app), Some("training"));
    pages.add_named(&settings::build(&app), Some("settings"));

    let main = column(0);
    main.set_hexpand(true);
    main.append(&top_bar(&app));
    main.append(pages);

    let shell = row(0);
    shell.append(&sidebar(&app));
    shell.append(&main);

    let overlay = gtk::Overlay::builder().child(&shell).build();
    overlay.add_overlay(&app.toasts);

    // The title bar lives in the page, next to the model.
    let no_titlebar = row(0);
    no_titlebar.set_visible(false);
    window.set_titlebar(Some(&no_titlebar));
    window.set_child(Some(&overlay));
    shortcuts(&app);

    {
        let app = app.clone();
        window.connect_is_active_notify(move |w| {
            if w.is_active() {
                let app = app.clone();
                later(async move { app.reload().await });
            }
        });
    }
    let result = app.clone();
    {
        later(async move {
            match app.vault() {
                None => app.pages.set_visible_child_name("welcome"),
                Some(path) => {
                    app.pages.set_visible_child_name("chat");
                    // The folder may be on a drive that isn't there right now.
                    if path.is_dir() {
                        app.reload().await;
                    } else {
                        app.pages.set_visible_child_name("settings");
                        app.toast(&format!("The vault folder {} is missing. Choose it again.", path.display()));
                    }
                }
            }
            app.refresh_models().await;
        });
    }
    window.present();
    result
}

/// Ctrl+1 to Ctrl+6 open the pages, in the order of the sidebar.
fn shortcuts(app: &Rc<App>) {
    let keys = gtk::ShortcutController::new();
    keys.set_scope(gtk::ShortcutScope::Global);
    let numbers = PAGES.iter().enumerate().map(|(i, (name, _))| (format!("<Control>{}", i + 1), *name));
    for (key, name) in numbers.chain([("<Control>comma".to_string(), "settings")]) {
        let pages = app.pages.clone();
        let open = gtk::CallbackAction::new(move |_, _| {
            // Before there is a vault the other pages have nothing to work with.
            if pages.visible_child_name().is_some_and(|p| p != "welcome") {
                pages.set_visible_child_name(name);
            }
            glib::Propagation::Stop
        });
        keys.add_shortcut(gtk::Shortcut::new(gtk::ShortcutTrigger::parse_string(&key), Some(open)));
    }
    app.window.add_controller(keys);
}

fn sidebar(app: &Rc<App>) -> gtk::Widget {
    let side = column(2);
    side.add_css_class("side");

    let brand = label("ODoc", "brand");
    side.append(&brand);

    let mut first: Option<gtk::ToggleButton> = None;
    let mut buttons = vec![];
    for (i, (name, title)) in PAGES.into_iter().enumerate() {
        if name == "settings" {
            let space = column(0);
            space.set_vexpand(true);
            side.append(&space);
        }
        let button = gtk::ToggleButton::builder().child(&label(title, "nav-label")).css_classes(["nav"]).build();
        button.set_tooltip_text(Some(&format!("Ctrl+{}", i + 1)));
        match &first {
            Some(f) => button.set_group(Some(f)),
            None => first = Some(button.clone()),
        }
        let pages = app.pages.clone();
        button.connect_clicked(move |_| pages.set_visible_child_name(name));
        side.append(&button);
        buttons.push((name, button));
    }

    let side_ref = side.clone();
    app.pages.connect_visible_child_name_notify(move |pages| {
        let current = pages.visible_child_name().unwrap_or_default();
        side_ref.set_visible(current != "welcome");
        for (name, button) in &buttons {
            if current == *name {
                button.set_active(true);
            }
        }
    });
    side.set_visible(false);
    side.upcast()
}

fn top_bar(app: &Rc<App>) -> gtk::Widget {
    let bar = row(10);
    let model = row(10);
    model.set_visible(false);
    bar.add_css_class("topbar");

    let dot = gtk::Box::builder().css_classes(["dot"]).valign(gtk::Align::Center).build();
    let status = label("Looking for models", "muted");
    status.set_ellipsize(gtk::pango::EllipsizeMode::End);
    let picker = gtk::DropDown::new(
        Some(gtk::StringList::new(&[])),
        // Names the text to search in; hosted services can list hundreds.
        Some(gtk::PropertyExpression::new(gtk::StringObject::static_type(), gtk::Expression::NONE, "string")),
    );
    picker.set_search_match_mode(gtk::StringFilterMatchMode::Substring);
    picker.set_tooltip_text(Some("Model"));
    picker.set_visible(false);
    let space = row(0);
    space.set_hexpand(true);

    let working = row(8);
    let spinner = gtk::Spinner::new();
    working.append(&spinner);
    working.append(&label("Working", "muted"));
    let stop = gtk::Button::builder().label("Stop").css_classes(["quiet"]).build();
    working.append(&stop);
    working.set_visible(false);
    {
        let app = app.clone();
        stop.connect_clicked(move |_| app.stop());
    }

    let retry = widgets::small_button("Reconnect", "Look for models again");
    {
        let app = app.clone();
        retry.connect_clicked(move |_| {
            let app = app.clone();
            later(async move { app.refresh_models().await });
        });
    }
    retry.set_visible(false);

    for w in [dot.upcast_ref::<gtk::Widget>(), status.upcast_ref(), picker.upcast_ref(), retry.upcast_ref()] {
        model.append(w);
    }
    bar.append(&model);
    {
        // On the Welcome page nobody has chosen a model yet.
        let model = model.clone();
        app.pages.connect_visible_child_name_notify(move |pages| {
            model.set_visible(pages.visible_child_name().is_some_and(|p| p != "welcome"));
        });
    }
    bar.append(&space);
    bar.append(&working);
    bar.append(&gtk::WindowControls::new(gtk::PackType::End));

    // Filling the picker also fires its change signal.
    let filling = Rc::new(Cell::new(false));
    {
        let (app, filling) = (app.clone(), filling.clone());
        picker.connect_selected_notify(move |p| {
            if filling.get() {
                return;
            }
            if let Some(item) = p.selected_item().and_downcast::<gtk::StringObject>() {
                app.update_config(|c| c.set_model(Some(item.string().to_string())));
            }
        });
    }
    app.listen(move |app, event| match event {
        Event::Models => {
            let models = app.models.borrow();
            let names: Vec<&str> = models.iter().flatten().map(String::as_str).collect();
            filling.set(true);
            picker.set_model(Some(&gtk::StringList::new(&names)));
            let current = app.config.borrow().model();
            picker.set_enable_search(names.len() > 12);
            if let Some(i) = names.iter().position(|n| Some(*n) == current.as_deref()) {
                picker.set_selected(i as u32);
            }
            filling.set(false);
            picker.set_visible(!names.is_empty());
            status.set_visible(names.is_empty());
            retry.set_visible(names.is_empty());
            let provider = app.config.borrow().provider();
            let name = &provider.name;
            status.set_label(&if models.is_ok() { format!("{name} has no models") } else { format!("{name} is not connected") });
            picker.set_tooltip_text(Some(&format!("Model, from {name}")));
            status.set_tooltip_text(models.as_ref().err().map(String::as_str));
            dot.set_css_classes(if names.is_empty() { &["dot"] } else { &["dot", "on"] });
        }
        Event::Busy => {
            working.set_visible(app.is_busy());
            spinner.set_spinning(app.is_busy());
        }
        _ => {}
    });

    let handle = gtk::WindowHandle::builder().child(&bar).build();
    handle.upcast()
}

/// Gives `target` the keyboard focus each time `page` comes on screen.
fn focus_when_shown(page: &impl IsA<gtk::Widget>, target: &impl IsA<gtk::Widget>) {
    let target = target.clone();
    page.connect_map(move |_| {
        let target = target.clone();
        glib::idle_add_local_once(move || {
            target.grab_focus();
        });
    });
}
