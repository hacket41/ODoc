use super::clamp::clamp;
use super::settings::key_hint;
use super::widgets::{button, column, folder_field, label, paragraph};
use crate::app::{later, App};
use engine::settings::{parse_path, suggested_vault};
use gtk::prelude::*;
use std::rc::Rc;

pub fn build(app: &Rc<App>) -> gtk::Widget {
    let page = column(10);
    page.set_margin_start(24);
    page.set_margin_end(24);

    page.append(&label("Welcome to ODoc", "display"));
    let about = paragraph("Your coding sessions become linked notes in an Obsidian vault, and past mistakes come back before you repeat them.", "lead");
    about.set_margin_bottom(18);
    page.append(&about);

    page.append(&label("Vault folder", "h3"));
    let (field, entry) = folder_field(app, "Vault folder");
    entry.set_text(&suggested_vault().to_string_lossy());
    page.append(&field);
    page.append(&paragraph("A vault you already use works too. Nothing in it is replaced.", "muted"));

    // Whoever has a key in the environment, or uses a local model, needs none.
    let provider = app.config.borrow().provider();
    let ask = provider.needs_key && app.config.borrow().api_key(&provider).is_empty();
    let key = gtk::PasswordEntry::builder().hexpand(true).placeholder_text("Paste your API key").build();
    key.update_property(&[gtk::accessible::Property::Label("API key")]);
    if ask {
        let title = label(&format!("{} key", provider.name), "h3");
        title.set_margin_top(14);
        page.append(&title);
        page.append(&key);
        page.append(&key_hint(&provider));
        page.append(&paragraph("You can leave this empty and choose another model, or a local one, in Settings.", "muted"));
    }

    let error = paragraph("", "error");
    error.set_visible(false);
    page.append(&error);
    let start = button("Start", "primary");
    start.set_halign(gtk::Align::Start);
    start.set_margin_top(14);
    page.append(&start);

    let app = app.clone();
    start.connect_clicked(move |start| {
        let (app, error, start) = (app.clone(), error.clone(), start.clone());
        let (text, key, id) = (entry.text(), key.text(), provider.id.clone());
        start.set_sensitive(false);
        later(async move {
            let result = async {
                app.use_vault(parse_path(&text)?).await?;
                if !key.trim().is_empty() {
                    engine::keys::save(&id, &key)?;
                    app.refresh_models().await;
                }
                anyhow::Ok(())
            };
            let result = result.await;
            start.set_sensitive(true);
            error.set_visible(result.is_err());
            match result {
                Ok(()) => app.pages.set_visible_child_name("chat"),
                Err(e) => error.set_label(&format!("{e:#}")),
            }
        });
    });
    let centred = clamp(&page, 560);
    centred.set_valign(gtk::Align::Center);
    centred.upcast()
}
