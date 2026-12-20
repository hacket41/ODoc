use super::widgets::{button, column, folder_field, label, paragraph};
use crate::app::{later, App};
use crate::config::parse_path;
use gtk::prelude::*;
use std::rc::Rc;

pub fn build(app: &Rc<App>) -> gtk::Widget {
    let page = column(14);
    page.add_css_class("welcome");
    page.set_halign(gtk::Align::Center);
    page.set_valign(gtk::Align::Center);
    page.set_size_request(560, -1);

    page.append(&label("ODoc", "display"));
    let about = paragraph(
        "Choose a folder for your Obsidian vault. Your patterns, mistakes, lessons and session summaries are kept there as Markdown.",
        "lead",
    );
    about.set_max_width_chars(60);
    page.append(&about);
    let (field, entry) = folder_field(app, "Vault folder");
    let suggested = dirs::document_dir().or_else(dirs::home_dir).unwrap_or_default().join("ODoc Vault");
    entry.set_text(&suggested.to_string_lossy());
    page.append(&field);
    page.append(&paragraph("A vault you already use works too. Nothing in it is replaced.", "muted"));
    let error = paragraph("", "error");
    error.set_visible(false);
    page.append(&error);
    let start = button("Use this folder", "primary");
    start.set_halign(gtk::Align::Start);
    page.append(&start);

    let app = app.clone();
    start.connect_clicked(move |start| {
        let (app, error, start, text) = (app.clone(), error.clone(), start.clone(), entry.text());
        start.set_sensitive(false);
        later(async move {
            let result = match parse_path(&text) {
                Ok(path) => app.use_vault(path).await,
                Err(e) => Err(e),
            };
            start.set_sensitive(true);
            error.set_visible(result.is_err());
            match result {
                Ok(()) => app.pages.set_visible_child_name("document"),
                Err(e) => error.set_label(&format!("{e:#}")),
            }
        });
    });
    page.upcast()
}
