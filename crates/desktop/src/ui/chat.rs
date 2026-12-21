use super::widgets::{button, clear, column, label, paragraph, row, scroller, swatch, text_area, text_of};
use super::{focus_when_shown, markdown};
use crate::app::{later, App, Event};
use agent_core::memory::WorkingMemory;
use agent_core::note::Note;
use agent_core::plain::plain;
use agent_core::ports::Role;
use gtk::prelude::*;
use gtk::{gdk, glib};
use std::cell::RefCell;
use std::rc::Rc;
use tokio::sync::mpsc;

struct Chat {
    app: Rc<App>,
    memory: RefCell<WorkingMemory>,
    log: gtk::Box,
    scroll: gtk::ScrolledWindow,
    input: gtk::TextView,
    empty: gtk::Box,
    actions: gtk::Box,
}

pub fn build(app: &Rc<App>) -> gtk::Widget {
    let empty = column(8);
    empty.set_valign(gtk::Align::Center);
    empty.set_vexpand(true);
    empty.append(&paragraph("What are you working on?", "display"));
    empty.append(&paragraph(
        "Before each answer, ODoc looks through your vault for mistakes and lessons that apply.",
        "lead",
    ));

    let log = column(22);
    let content = column(0);
    content.add_css_class("chat-log");
    content.append(&empty);
    content.append(&log);
    let scroll = scroller(&content);

    let (field, input) = text_area("Ask about your code, or paste an error");
    field.set_hexpand(true);
    field.set_size_request(-1, 84);
    let send = button("Send", "primary");
    send.set_valign(gtk::Align::End);
    let composer = row(10);
    composer.append(&field);
    composer.append(&send);

    let save = button("Save chat to vault", "secondary");
    let reset = button("New chat", "quiet");
    let actions = row(8);
    actions.append(&save);
    actions.append(&reset);
    actions.set_visible(false);

    let page = column(12);
    page.add_css_class("page");
    page.append(&scroll);
    page.append(&actions);
    page.append(&composer);
    focus_when_shown(&page, &input);

    let chat = Rc::new(Chat {
        app: app.clone(),
        memory: RefCell::default(),
        log,
        scroll,
        input: input.clone(),
        empty,
        actions: actions.clone(),
    });

    {
        let chat = chat.clone();
        send.connect_clicked(move |_| chat.send());
    }
    {
        let chat = chat.clone();
        let keys = gtk::EventControllerKey::new();
        keys.connect_key_pressed(move |_, key, _, state| {
            let enter = matches!(key, gdk::Key::Return | gdk::Key::KP_Enter);
            if enter && !state.contains(gdk::ModifierType::SHIFT_MASK) {
                chat.send();
                return glib::Propagation::Stop;
            }
            glib::Propagation::Proceed
        });
        input.add_controller(keys);
    }
    {
        let chat = chat.clone();
        save.connect_clicked(move |_| {
            let chat = chat.clone();
            later(async move {
                let transcript = chat.memory.borrow().as_transcript();
                match chat.app.document(transcript).await {
                    Ok(saved) => chat.app.toast(&format!("{} notes saved to your vault", saved.len())),
                    Err(e) => chat.app.toast(&e.to_string()),
                }
            });
        });
    }
    {
        let chat = chat.clone();
        reset.connect_clicked(move |_| {
            *chat.memory.borrow_mut() = WorkingMemory::default();
            clear(&chat.log);
            chat.empty.set_visible(true);
            chat.actions.set_visible(false);
            chat.input.grab_focus();
        });
    }
    app.listen(move |app, event| {
        if event == Event::Busy {
            send.set_sensitive(!app.is_busy());
            actions.set_sensitive(!app.is_busy());
        }
    });
    page.upcast()
}

impl Chat {
    fn send(self: &Rc<Self>) {
        let text = text_of(&self.input).trim().to_string();
        if text.is_empty() || self.app.is_busy() {
            return;
        }
        let agent = match self.app.agent() {
            Ok(agent) => agent,
            Err(e) => return self.app.toast(&e.to_string()),
        };
        self.input.buffer().set_text("");
        self.empty.set_visible(false);
        self.memory.borrow_mut().push(Role::User, &text);

        let question = paragraph(&text, "question");
        question.set_selectable(true);
        question.set_halign(gtk::Align::End);
        self.log.append(&question);

        let remembered: Vec<Note> =
            agent.remembered(&self.app.notes.borrow(), &text).into_iter().cloned().collect();
        let answer = column(12);
        if !remembered.is_empty() {
            answer.append(&self.recalled(&remembered));
        }
        let live = paragraph("Thinking", "muted");
        answer.append(&live);
        self.log.append(&answer);
        self.scroll_down();

        let chat = self.clone();
        let turns = self.memory.borrow().turns.clone();
        later(async move {
            let (tx, mut rx) = mpsc::unbounded_channel::<String>();
            {
                let (chat, live) = (chat.clone(), live.clone());
                later(async move {
                    let mut text = String::new();
                    while let Some(piece) = rx.recv().await {
                        text.push_str(&piece);
                        live.remove_css_class("muted");
                        live.set_label(&plain(&text));
                        chat.scroll_down();
                    }
                });
            }
            let result = chat.app.run_job(async move { agent.chat(&turns, &remembered, tx).await }).await;
            match result {
                Ok(reply) => {
                    let reply = plain(&reply);
                    answer.remove(&live);
                    answer.append(&markdown::render(&chat.app, &reply));
                    chat.memory.borrow_mut().push(Role::Assistant, reply);
                }
                Err(e) => {
                    // Without an answer the question must not stay in the
                    // conversation; it goes back in the box to send again.
                    chat.memory.borrow_mut().turns.pop();
                    answer.append(&paragraph(&e.to_string(), "error"));
                    if text_of(&chat.input).is_empty() {
                        chat.input.buffer().set_text(&text);
                    }
                }
            }
            chat.actions.set_visible(!chat.memory.borrow().turns.is_empty());
            chat.scroll_down();
        });
    }

    fn recalled(&self, notes: &[Note]) -> gtk::Widget {
        let flow = gtk::FlowBox::builder()
            .selection_mode(gtk::SelectionMode::None)
            .max_children_per_line(4)
            .column_spacing(6)
            .row_spacing(6)
            .halign(gtk::Align::Start)
            .build();
        for note in notes {
            let inner = row(7);
            inner.append(&swatch(note.kind));
            let name = label(&note.title, "chip-label");
            name.set_ellipsize(gtk::pango::EllipsizeMode::End);
            name.set_max_width_chars(32);
            inner.append(&name);
            let chip = gtk::Button::builder().child(&inner).css_classes(["chip"]).tooltip_text(&note.title).build();
            let (app, title) = (self.app.clone(), note.title.clone());
            chip.connect_clicked(move |_| app.open_note(&title));
            flow.append(&chip);
        }
        let all = column(6);
        all.append(&label("Remembered from your vault", "muted"));
        all.append(&flow);
        all.upcast()
    }

    fn scroll_down(&self) {
        let adj = self.scroll.vadjustment();
        // After layout, when the new height is known.
        glib::timeout_add_local_once(std::time::Duration::from_millis(40), move || {
            adj.set_value(adj.upper() - adj.page_size());
        });
    }
}
