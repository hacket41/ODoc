//! Pictures of every page, to look at after a change. Needs no real display:
//! see `docs/development/testing.md`.

use crate::app::{App, Event};
use gtk::prelude::*;
use gtk::{glib, gsk};
use std::path::Path;
use std::rc::Rc;
use std::time::{Duration, Instant};

fn wait(seconds: f64) {
    let end = Instant::now() + Duration::from_secs_f64(seconds);
    while Instant::now() < end {
        while glib::MainContext::default().iteration(false) {
            if Instant::now() > end {
                return;
            }
        }
        std::thread::sleep(Duration::from_millis(4));
    }
}

fn save(app: &Rc<App>, path: &Path) {
    let window = &app.window;
    let (w, h) = (window.width(), window.height());
    // Between a change and the next frame there is nothing to take a picture of.
    let node = (0..160).find_map(|_| {
        let snapshot = gtk::Snapshot::new();
        gtk::WidgetPaintable::new(Some(window)).snapshot(&snapshot, f64::from(w), f64::from(h));
        snapshot.to_node().or_else(|| {
            wait(0.05);
            None
        })
    });
    let node = node.expect("nothing was drawn");
    let renderer = gsk::CairoRenderer::new();
    renderer.realize_for_display(&gtk::prelude::WidgetExt::display(window)).unwrap();
    renderer.render_texture(&node, None).save_to_png(path).unwrap();
    renderer.unrealize();
}

#[test]
#[ignore = "needs a display and writes files"]
fn screens() {
    let out = std::path::PathBuf::from(std::env::var("ODOC_SCREENS").expect("set ODOC_SCREENS to a folder"));
    gtk::init().unwrap();
    let gtk_app = gtk::Application::builder().application_id("dev.odoc.screens").flags(gtk::gio::ApplicationFlags::NON_UNIQUE).build();
    gtk_app.register(gtk::gio::Cancellable::NONE).unwrap();
    let app = super::build(&gtk_app);
    wait(2.0);
    if app.vault().is_none() {
        return save(&app, &out.join("welcome.png"));
    }
    let first = app.notes.borrow().first().map(|n| n.title.clone());
    *app.selected.borrow_mut() = first;
    app.emit(Event::Notes);
    // One theme for each run: Broadway's script fails when it is switched.
    let theme = if app.config.borrow().is_light() { "light" } else { "dark" };
    for (page, _) in super::PAGES {
        app.pages.set_visible_child_name(page);
        wait(if page == "mindmap" { 1.5 } else { 0.5 });
        save(&app, &out.join(format!("{page}-{theme}.png")));
    }
    // With a question, also a conversation, from the model in the settings.
    let Ok(question) = std::env::var("ODOC_ASK") else { return };
    app.pages.set_visible_child_name("chat");
    let page = app.pages.visible_child().unwrap();
    let input: gtk::TextView = find(&page).unwrap();
    input.buffer().set_text(&question);
    let mut buttons = vec![];
    find_all::<gtk::Button>(&page, &mut buttons);
    buttons.iter().find(|b| b.label().is_some_and(|l| l == "Send")).unwrap().emit_clicked();
    let mut shot = 0;
    while shot == 0 || (app.is_busy() && shot < 100) {
        wait(2.0);
        shot += 1;
        save(&app, &out.join(format!("ask-{theme}-{shot:02}.png")));
    }
    wait(2.0);
    save(&app, &out.join(format!("ask-{theme}-end.png")));
}

fn find<T: IsA<gtk::Widget>>(root: &gtk::Widget) -> Option<T> {
    let mut all = vec![];
    find_all(root, &mut all);
    all.into_iter().next()
}

fn find_all<T: IsA<gtk::Widget>>(root: &gtk::Widget, found: &mut Vec<T>) {
    found.extend(root.clone().downcast::<T>());
    let mut child = root.first_child();
    while let Some(c) = child {
        find_all(&c, found);
        child = c.next_sibling();
    }
}
