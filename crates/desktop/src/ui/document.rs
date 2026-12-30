use super::clamp::clamp;
use super::focus_when_shown;
use super::widgets::{button, clear, column, heading, label, paragraph, row, scroller, swatch, text_area, text_of};
use crate::app::{finish, later, spawn, App, Event};
use agent_core::agent::{Documented, Progress};
use gtk::prelude::*;
use std::cell::{Cell, RefCell};
use std::path::PathBuf;
use std::rc::Rc;

pub fn build(app: &Rc<App>) -> gtk::Widget {
    let head = heading(
        "Document a session",
        "Sorted into patterns, errors, lessons and a summary, and linked in your vault.",
    );
    let (field, input) = text_area("Paste notes, an error log, a diff or a conversation");
    field.set_vexpand(true);
    field.set_size_request(-1, 220);

    let go = button("Document", "primary");
    let capture = button("Load recent project work", "quiet");
    let session = button(START, "quiet");
    let actions = row(10);
    actions.append(&go);
    actions.append(&capture);
    actions.append(&session);
    // The project whose session was loaded into the field: it closes once that
    // is documented.
    let loaded: Rc<RefCell<Option<PathBuf>>> = Rc::default();
    let running = Rc::new(Cell::new(false));

    let results = column(2);
    let content = column(16);
    content.append(&head);
    content.append(&field);
    content.append(&actions);
    content.append(&results);
    let page = scroller(&clamp(&content, 760));
    content.add_css_class("page");
    focus_when_shown(&page, &input);

    {
        let (app, input, loaded) = (app.clone(), input.clone(), loaded.clone());
        capture.connect_clicked(move |button| {
            // What is loaded now is the last day, not the session.
            loaded.replace(None);
            let Some(project) = app.config.borrow().project_path.clone() else {
                app.pages.set_visible_child_name("settings");
                return app.toast("Choose a project folder first");
            };
            let (app, input, button) = (app.clone(), input.clone(), button.clone());
            button.set_sensitive(false);
            later(async move {
                match finish(spawn(async move { tools::project::capture(&project).await })).await {
                    Ok(text) if text.is_empty() => app.toast("Nothing has changed in the last day"),
                    Ok(text) => input.buffer().set_text(&text),
                    Err(e) => app.toast(&format!("{e:#}")),
                }
                button.set_sensitive(true);
            });
        });
    }
    {
        let (app, session, running) = (app.clone(), session.clone(), running.clone());
        page.connect_map(move |_| show_session(&app, &session, &running));
    }
    {
        let (app, input, loaded, running) = (app.clone(), input.clone(), loaded.clone(), running.clone());
        session.connect_clicked(move |button| {
            let Some(project) = app.config.borrow().project_path.clone() else {
                app.pages.set_visible_child_name("settings");
                return app.toast("Choose a project folder first");
            };
            let (app, input, loaded, running, button) =
                (app.clone(), input.clone(), loaded.clone(), running.clone(), button.clone());
            button.set_sensitive(false);
            let name = tools::project::name(&project);
            later(async move {
                if !running.get() {
                    match finish(spawn(async move { tools::project::start(&project).await })).await {
                        Ok(_) => {
                            set_running(&button, &running, true);
                            app.toast(&format!("Documenting {name} from now. Press {STOP} when you are done"));
                        }
                        Err(e) => app.toast(&format!("{e:#}")),
                    }
                    return button.set_sensitive(true);
                }
                let folder = project.clone();
                let work = spawn(async move {
                    let session = tools::project::running(&folder).await?;
                    let Some(session) = session else { return Ok(None) };
                    let text = tools::project::capture_session(&folder, &session).await?;
                    if text.is_empty() {
                        tools::project::end(&folder).await?;
                    }
                    Ok(Some(text))
                });
                match finish(work).await {
                    Ok(None) => {
                        set_running(&button, &running, false);
                        app.toast("No session is running on this project");
                    }
                    Ok(Some(text)) if text.is_empty() => {
                        set_running(&button, &running, false);
                        app.toast(&format!("Nothing has changed on {name} since the session began"));
                    }
                    Ok(Some(text)) => {
                        input.buffer().set_text(&text);
                        loaded.replace(Some(project));
                        app.toast("Read it over, then press Document. The session closes once it is documented");
                    }
                    Err(e) => app.toast(&format!("{e:#}")),
                }
                button.set_sensitive(true);
            });
        });
    }
    {
        let (app, input, results) = (app.clone(), input.clone(), results.clone());
        let (session, loaded, running) = (session.clone(), loaded.clone(), running.clone());
        go.connect_clicked(move |_| {
            let source = text_of(&input);
            if source.trim().is_empty() {
                input.grab_focus();
                return app.toast("Paste something to document first");
            }
            let (app, input, results) = (app.clone(), input.clone(), results.clone());
            let (session, loaded, running) = (session.clone(), loaded.clone(), running.clone());
            clear(&results);
            let wait = paragraph(READING, "muted");
            wait.add_css_class("waiting");
            results.append(&wait);
            // Steps that arrive after the outcome are already in it.
            let done = Rc::new(Cell::new(false));
            let on_step = {
                let (app, results, done) = (app.clone(), results.clone(), done.clone());
                move |step| {
                    if done.get() {
                        return;
                    }
                    match step {
                        Progress::Reading => wait.set_text(READING),
                        Progress::Writing(n) => wait.set_text(&format!("Writing {n} note{}", if n == 1 { "" } else { "s" })),
                        Progress::Wrote(entry) => results.append(&note_row(&app, &entry)),
                        Progress::Indexing => wait.set_text("Updating the indexes and the mind map"),
                    }
                }
            };
            later(async move {
                let outcome = app.document(source.clone(), on_step).await;
                done.set(true);
                clear(&results);
                match outcome {
                    Ok(saved) => {
                        if text_of(&input) == source {
                            input.buffer().set_text("");
                        }
                        show(&app, &results, &saved);
                        if let Some(project) = loaded.take() {
                            match finish(spawn(async move { tools::project::end(&project).await })).await {
                                Ok(()) => set_running(&session, &running, false),
                                Err(e) => app.toast(&format!("{e:#}")),
                            }
                        }
                    }
                    Err(e) => results.append(&paragraph(&format!("{e:#}"), "error")),
                }
            });
        });
    }
    app.listen(move |app, event| {
        if event == Event::Busy {
            go.set_sensitive(!app.is_busy());
        }
    });
    page.upcast()
}

const READING: &str = "Reading the session. This can take a few minutes on a local model.";
const START: &str = "Start session";
const STOP: &str = "Stop session";

fn set_running(button: &gtk::Button, running: &Cell<bool>, now: bool) {
    running.set(now);
    button.set_label(if now { STOP } else { START });
}

/// Shows whether a session runs on the project; `odoc` may have begun or ended it.
fn show_session(app: &Rc<App>, button: &gtk::Button, running: &Rc<Cell<bool>>) {
    let Some(project) = app.config.borrow().project_path.clone() else {
        return set_running(button, running, false);
    };
    let (button, running) = (button.clone(), running.clone());
    later(async move {
        let found = finish(spawn(async move { tools::project::running(&project).await })).await;
        set_running(&button, &running, matches!(found, Ok(Some(_))));
    });
}

fn show(app: &Rc<App>, results: &gtk::Box, saved: &[Documented]) {
    results.append(&label("Saved to your vault", "h2"));
    // The session's folder: the summary's, above its category folder.
    let summary = saved.iter().find(|d| d.note.kind == agent_core::note::NoteKind::Summary && !d.repeated);
    if let Some(folder) = summary.and_then(|s| std::path::Path::new(&s.file).parent()?.parent()) {
        let place = paragraph(&format!("In {}", folder.display()), "muted");
        place.set_selectable(true);
        results.append(&place);
    }
    for entry in saved {
        results.append(&note_row(app, entry));
    }
}

/// A written note: its kind, title and file, and whether it is new. Opens it.
fn note_row(app: &Rc<App>, entry: &Documented) -> gtk::Button {
    let note = &entry.note;
    let line = row(12);
    line.append(&swatch(note.kind));
    let text = column(2);
    text.set_hexpand(true);
    text.append(&paragraph(&note.title, "item-title"));
    let file = label(&entry.file, "muted");
    file.set_ellipsize(gtk::pango::EllipsizeMode::Start);
    file.set_halign(gtk::Align::Start);
    file.set_tooltip_text(Some(&entry.file));
    text.append(&file);
    line.append(&text);
    let state = match (entry.repeated, note.occurrences) {
        (false, _) => "new".into(),
        (true, 1) => "known already".to_string(),
        (true, times) => format!("seen {times} times"),
    };
    line.append(&label(&format!("{}, {state}", note.kind.folder()), "muted"));
    let item = gtk::Button::builder().child(&line).css_classes(["item", "arrive"]).build();
    let (app, title) = (app.clone(), note.title.clone());
    item.connect_clicked(move |_| app.open_note(&title));
    item
}
