//! Small builders the pages share.

use crate::app::{App, Event};
use agent_core::note::NoteKind;
use gtk::prelude::*;
use gtk::{gio, pango};
use std::cell::Cell;
use std::rc::Rc;

pub fn column(spacing: i32) -> gtk::Box {
    gtk::Box::new(gtk::Orientation::Vertical, spacing)
}

pub fn row(spacing: i32) -> gtk::Box {
    gtk::Box::new(gtk::Orientation::Horizontal, spacing)
}

pub fn label(text: &str, class: &str) -> gtk::Label {
    gtk::Label::builder().label(text).xalign(0.0).css_classes([class]).build()
}

pub fn paragraph(text: &str, class: &str) -> gtk::Label {
    let l = label(text, class);
    l.set_wrap(true);
    l.set_wrap_mode(pango::WrapMode::WordChar);
    l
}

pub fn button(text: &str, class: &str) -> gtk::Button {
    gtk::Button::builder().label(text).css_classes([class]).valign(gtk::Align::Center).build()
}

/// Runs `fill` when `event` comes, but only while `page` is on screen. A page
/// that is not is filled once, when it is next opened.
pub fn when_seen(app: &Rc<App>, page: &impl IsA<gtk::Widget>, event: Event, fill: impl Fn(&Rc<App>) + 'static) {
    let fill = Rc::new(fill);
    let stale = Rc::new(Cell::new(true));
    {
        let (app, fill, stale) = (app.clone(), fill.clone(), stale.clone());
        page.connect_map(move |_| {
            if stale.replace(false) {
                fill(&app);
            }
        });
    }
    let page = page.clone();
    app.listen(move |app, e| {
        if e == event {
            stale.set(!page.is_mapped());
            if page.is_mapped() {
                fill(app);
            }
        }
    });
}

/// A few choices next to each other. Calls `pick` with the one the user takes.
pub fn segments(names: &[&str], current: usize, pick: impl Fn(usize) + 'static) -> (gtk::Box, Vec<gtk::ToggleButton>) {
    let line = row(2);
    line.add_css_class("segments");
    line.set_halign(gtk::Align::Start);
    let pick = Rc::new(pick);
    let mut buttons: Vec<gtk::ToggleButton> = vec![];
    for (i, name) in names.iter().enumerate() {
        let b = gtk::ToggleButton::builder().label(*name).active(i == current).build();
        b.set_group(buttons.first());
        let pick = pick.clone();
        b.connect_clicked(move |b| {
            if b.is_active() {
                pick(i);
            }
        });
        line.append(&b);
        buttons.push(b);
    }
    (line, buttons)
}

/// A small button. Text rather than an icon: icon themes draw their own pictures.
pub fn small_button(text: &str, about: &str) -> gtk::Button {
    let b = button(text, "quiet");
    b.add_css_class("small-action");
    b.set_tooltip_text(Some(about));
    b
}

pub fn scroller(child: &impl IsA<gtk::Widget>) -> gtk::ScrolledWindow {
    gtk::ScrolledWindow::builder()
        .child(child)
        .hscrollbar_policy(gtk::PolicyType::Never)
        .hexpand(true)
        .vexpand(true)
        .build()
}

pub fn clear(container: &gtk::Box) {
    while let Some(child) = container.first_child() {
        container.remove(&child);
    }
}

/// Coloured mark for a category. Always next to its name, never on its own.
pub fn swatch(kind: NoteKind) -> gtk::Box {
    gtk::Box::builder().css_classes(["swatch", kind.slug()]).valign(gtk::Align::Center).build()
}

/// Page title, one line about it, and room for buttons on the right.
pub fn heading(title: &str, about: &str) -> gtk::Box {
    let text = column(6);
    text.set_hexpand(true);
    text.append(&paragraph(title, "page-title"));
    text.append(&paragraph(about, "muted"));
    let head = row(10);
    head.append(&text);
    head
}

/// A text area with a hint that shows while it is empty.
pub fn text_area(hint: &str) -> (gtk::Overlay, gtk::TextView) {
    let view = gtk::TextView::builder()
        .wrap_mode(gtk::WrapMode::WordChar)
        .accepts_tab(false)
        .top_margin(12)
        .bottom_margin(12)
        .left_margin(14)
        .right_margin(14)
        .build();
    view.update_property(&[gtk::accessible::Property::Label(hint)]);
    let hint = paragraph(hint, "hint");
    hint.set_valign(gtk::Align::Start);
    hint.set_can_target(false);
    let scroll = gtk::ScrolledWindow::builder().child(&view).hscrollbar_policy(gtk::PolicyType::Never).build();
    let overlay = gtk::Overlay::builder().child(&scroll).css_classes(["field"]).build();
    overlay.add_overlay(&hint);
    view.buffer().connect_changed(move |b| hint.set_visible(b.char_count() == 0));
    (overlay, view)
}

pub fn text_of(view: &gtk::TextView) -> String {
    let b = view.buffer();
    b.text(&b.start_iter(), &b.end_iter(), false).to_string()
}

/// Path entry with a Browse button that fills it.
pub fn folder_field(app: &Rc<App>, name: &str) -> (gtk::Box, gtk::Entry) {
    let entry = gtk::Entry::builder().hexpand(true).build();
    entry.update_property(&[gtk::accessible::Property::Label(name)]);
    let browse = button("Browse", "secondary");
    let (app, target, title) = (app.clone(), entry.clone(), name.to_string());
    browse.connect_clicked(move |_| {
        let (toaster, target) = (app.clone(), target.clone());
        let dialog = gtk::FileDialog::builder().title(&title).modal(true).build();
        dialog.select_folder(Some(&app.window), gio::Cancellable::NONE, move |chosen| {
            match chosen.map(|f| f.path()) {
                Ok(Some(path)) => {
                    target.set_text(&path.to_string_lossy());
                    target.emit_activate();
                }
                Ok(None) => toaster.toast("Choose a folder on this computer"),
                Err(e) if e.matches(gtk::DialogError::Dismissed) || e.matches(gtk::DialogError::Cancelled) => {}
                Err(e) => toaster.toast(&format!("The folder picker failed: {e}. Type the path instead.")),
            }
        });
    });
    let field = row(8);
    field.append(&entry);
    field.append(&browse);
    (field, entry)
}
