use super::clamp::clamp;
use super::widgets::{button, clear, column, heading, label, paragraph, row, scroller, when_seen};
use crate::app::{finish, later, spawn, App, Event};
use agent_core::note::{Note, NoteKind};
use gtk::prelude::*;
use obsidian_store::vault::VaultStore;
use std::rc::Rc;

pub fn build(app: &Rc<App>) -> gtk::Widget {
    let head = heading(
        "Mistakes",
        "The ones that apply go to the model with every question. Repeated ones weigh more.",
    );
    let mistakes = column(2);

    let export = button("Export dataset", "secondary");
    export.set_halign(gtk::Align::Start);
    let dataset = column(10);
    dataset.add_css_class("section");
    dataset.append(&label("Fine-tune a model", "h2"));
    dataset.append(&paragraph(
        "Saves your notes as chat examples in Training/odoc-dataset.jsonl, for tools such as Unsloth and Axolotl. \
         ODoc does not run the training itself.",
        "muted",
    ));
    dataset.append(&export);

    let content = column(18);
    content.add_css_class("page");
    content.append(&head);
    content.append(&mistakes);
    content.append(&dataset);

    {
        let app = app.clone();
        export.connect_clicked(move |_| {
            let Some(vault) = app.vault() else { return };
            let app = app.clone();
            later(async move {
                let store = VaultStore::new(vault);
                match finish(spawn(async move { store.export_training().await })).await {
                    Ok((path, count)) => app.toast(&format!("{count} examples saved to {}", path.display())),
                    Err(e) => app.toast(&format!("{e:#}")),
                }
            });
        });
    }
    let fill = move |app: &Rc<App>| {
        clear(&mistakes);
        let notes = app.notes.borrow();
        let mut errors: Vec<&Note> = notes.iter().filter(|n| n.kind == NoteKind::Error).collect();
        errors.sort_by(|a, b| b.occurrences.cmp(&a.occurrences).then_with(|| a.title.cmp(&b.title)));
        export.set_sensitive(notes.iter().any(|n| n.kind != NoteKind::Summary));
        if errors.is_empty() {
            mistakes.append(&paragraph("No mistakes on record yet.", "lead"));
        }
        for note in errors {
            let line = row(14);
            let text = column(2);
            text.set_hexpand(true);
            text.append(&paragraph(&note.title, "item-title"));
            if let Some(tip) = note.section("Prevention") {
                let tip = label(&tip.lines().next().unwrap_or_default().replace(['`', '*'], ""), "muted");
                tip.set_ellipsize(gtk::pango::EllipsizeMode::End);
                text.append(&tip);
            }
            line.append(&text);
            let times = if note.occurrences == 1 { "once".into() } else { format!("{} times", note.occurrences) };
            let times = label(&times, "muted");
            line.append(&times);
            let item = gtk::Button::builder().child(&line).css_classes(["item"]).build();
            let (app, title) = (app.clone(), note.title.clone());
            item.connect_clicked(move |_| app.open_note(&title));
            mistakes.append(&item);
        }
    };
    let page = scroller(&clamp(&content, 760));
    when_seen(app, &page, Event::Notes, fill);
    page.upcast()
}
