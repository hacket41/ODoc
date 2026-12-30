use super::widgets::{button, clear, column, label, paragraph, row, scroller, swatch, text_area, text_of};
use super::clamp::clamp;
use super::markdown::Live;
use super::focus_when_shown;
use crate::app::{later, App, Event};
use agent_core::memory::WorkingMemory;
use agent_core::note::Note;
use agent_core::plain::plain;
use engine::pace::Pace;
use agent_core::ports::Role;
use gtk::prelude::*;
use gtk::{gdk, glib};
use std::cell::{Cell, RefCell};
use std::rc::Rc;
use tokio::sync::mpsc;

/// Widest that text is easy to read.
const WIDTH: i32 = 740;

struct Chat {
    app: Rc<App>,
    memory: RefCell<WorkingMemory>,
    log: gtk::Box,
    follow: Follow,
    input: gtk::TextView,
    empty: gtk::Box,
    actions: gtk::Box,
}

pub fn build(app: &Rc<App>) -> gtk::Widget {
    let empty = column(8);
    empty.set_valign(gtk::Align::Center);
    empty.set_vexpand(true);
    empty.append(&paragraph("What are you working on?", "display"));
    empty.append(&paragraph("ODoc checks your vault for mistakes and lessons that apply before it answers.", "lead"));

    let log = column(24);
    log.set_margin_bottom(24);
    let content = column(0);
    content.append(&empty);
    content.append(&log);
    let centred = clamp(&content, WIDTH);
    centred.set_margin_start(24);
    centred.set_margin_end(24);
    let scroll = scroller(&centred);

    let (field, input) = text_area("Ask about your code, or paste an error");
    let field_scroll = field.child().and_downcast::<gtk::ScrolledWindow>().expect("text_area has a scroller");
    // Grows with the text up to a point, then scrolls.
    field_scroll.set_propagate_natural_height(true);
    field_scroll.set_min_content_height(46);
    field_scroll.set_max_content_height(220);
    let send = button("Send", "primary");
    let save = button("Save to vault", "quiet");
    let reset = button("New chat", "quiet");
    let actions = row(2);
    actions.append(&reset);
    actions.append(&save);
    actions.set_visible(false);
    let space = row(0);
    space.set_hexpand(true);
    let buttons = row(8);
    buttons.add_css_class("composer");
    buttons.set_margin_start(8);
    buttons.append(&actions);
    buttons.append(&space);
    buttons.append(&send);

    let composer = column(0);
    composer.add_css_class("field");
    field.remove_css_class("field");
    composer.append(&field);
    composer.append(&buttons);
    let bottom = clamp(&composer, WIDTH);
    bottom.set_margin_start(24);
    bottom.set_margin_end(24);
    bottom.set_margin_bottom(22);

    let page = column(0);
    page.append(&scroll);
    page.append(&bottom);
    focus_when_shown(&page, &input);

    let chat = Rc::new(Chat {
        app: app.clone(),
        memory: RefCell::default(),
        log,
        follow: Follow::new(&scroll),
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
                match chat.app.document(transcript, |_| {}).await {
                    Ok(saved) => chat.app.toast(&format!("{} notes saved to your vault", saved.len())),
                    Err(e) => chat.app.toast(&format!("{e:#}")),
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
            Err(e) => return self.app.toast(&format!("{e:#}")),
        };
        self.input.buffer().set_text("");
        self.empty.set_visible(false);
        self.memory.borrow_mut().push(Role::User, &text);

        let question = paragraph(&text, "question");
        question.set_selectable(true);
        question.set_halign(gtk::Align::End);
        question.add_css_class("arrive");
        self.log.append(&question);

        let remembered: Vec<Note> =
            agent.remembered(&self.app.notes.borrow(), &text).into_iter().cloned().collect();
        let answer = column(12);
        answer.add_css_class("arrive");
        if !remembered.is_empty() {
            answer.append(&self.recalled(&remembered));
        }
        let waiting = paragraph("Thinking", "muted");
        waiting.add_css_class("waiting");
        waiting.set_halign(gtk::Align::Start);
        answer.append(&waiting);
        let live = Rc::new(Live::new(&self.app));
        answer.append(&live.root);
        self.log.append(&answer);
        self.follow.to_end();

        let chat = self.clone();
        let turns = self.memory.borrow().turns.clone();
        later(async move {
            let (tx, mut rx) = mpsc::unbounded_channel::<String>();
            let pace = Rc::new(RefCell::new(Pace::default()));
            {
                let (pace, waiting) = (pace.clone(), waiting.clone());
                later(async move {
                    while let Some(piece) = rx.recv().await {
                        waiting.set_visible(false);
                        pace.borrow_mut().push(&piece);
                    }
                });
            }
            let clock = play(&live, &pace);
            let result = chat.app.run_job(async move { agent.chat(&turns, &remembered, tx).await }).await;
            // Let the last words arrive at their own speed, if someone is looking.
            while result.is_ok() && live.root.is_mapped() && !pace.borrow().is_empty() {
                glib::timeout_future(std::time::Duration::from_millis(16)).await;
            }
            clock.remove();
            live.push(&pace.borrow_mut().take(f64::MAX));
            waiting.set_visible(false);

            let stopped = live.text();
            match result {
                Ok(reply) => chat.memory.borrow_mut().push(Role::Assistant, plain(&reply)),
                Err(e) if stopped.trim().is_empty() => {
                    // Without an answer the question must not stay in the
                    // conversation; it goes back in the box to send again.
                    chat.memory.borrow_mut().turns.pop();
                    answer.append(&paragraph(&format!("{e:#}"), "error"));
                    if text_of(&chat.input).is_empty() {
                        chat.input.buffer().set_text(&text);
                    }
                }
                Err(e) => {
                    chat.memory.borrow_mut().push(Role::Assistant, plain(&stopped));
                    answer.append(&paragraph(&format!("{e:#}"), "muted"));
                }
            }
            chat.actions.set_visible(!chat.memory.borrow().turns.is_empty());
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
        all.append(&label("From your vault", "muted"));
        all.append(&flow);
        all.upcast()
    }
}

/// Shows the reply frame by frame.
fn play(live: &Rc<Live>, pace: &Rc<RefCell<Pace>>) -> gtk::TickCallbackId {
    let (live, pace, last) = (live.clone(), pace.clone(), Cell::new(0));
    let still = !gtk::Settings::default().is_none_or(|s| s.is_gtk_enable_animations());
    live.root.clone().add_tick_callback(move |_, clock| {
        let now = clock.frame_time();
        let passed = if last.get() == 0 { 0.016 } else { (now - last.get()) as f64 / 1e6 };
        last.set(now);
        let piece = pace.borrow_mut().take(if still { f64::MAX } else { passed.min(0.1) });
        if !piece.is_empty() {
            live.push(&piece);
        }
        glib::ControlFlow::Continue
    })
}

/// Keeps the end of the conversation in view, until the reader scrolls away.
struct Follow {
    adjustment: gtk::Adjustment,
    pinned: Rc<Cell<bool>>,
}

impl Follow {
    fn new(scroll: &gtk::ScrolledWindow) -> Self {
        let adjustment = scroll.vadjustment();
        let pinned = Rc::new(Cell::new(true));
        let gliding = Rc::new(Cell::new(false));
        let end = |a: &gtk::Adjustment| a.upper() - a.page_size();
        {
            let (pinned, gliding) = (pinned.clone(), gliding.clone());
            let last = Cell::new(0.0);
            adjustment.connect_value_changed(move |a| {
                let up = a.value() < last.replace(a.value()) - 0.5;
                if end(a) - a.value() < 24.0 {
                    pinned.set(true);
                } else if up && !gliding.get() {
                    pinned.set(false);
                }
            });
        }
        {
            // The wheel wins over the glide.
            let pinned = pinned.clone();
            let wheel = gtk::EventControllerScroll::new(gtk::EventControllerScrollFlags::VERTICAL);
            wheel.set_propagation_phase(gtk::PropagationPhase::Capture);
            wheel.connect_scroll(move |_, _, dy| {
                if dy < 0.0 {
                    pinned.set(false);
                }
                glib::Propagation::Proceed
            });
            scroll.add_controller(wheel);
        }
        {
            let (pinned, scroll) = (pinned.clone(), scroll.clone());
            adjustment.connect_upper_notify(move |a| {
                if !pinned.get() || gliding.replace(true) {
                    return;
                }
                let (a, pinned, gliding) = (a.clone(), pinned.clone(), gliding.clone());
                scroll.add_tick_callback(move |_, _| {
                    let left = end(&a) - a.value();
                    if !pinned.get() || left < 1.0 {
                        if pinned.get() {
                            a.set_value(end(&a));
                        }
                        gliding.set(false);
                        return glib::ControlFlow::Break;
                    }
                    a.set_value(a.value() + (left * 0.25).max(1.0));
                    glib::ControlFlow::Continue
                });
            });
        }
        Self { adjustment, pinned }
    }

    fn to_end(&self) {
        self.pinned.set(true);
        // The new height is known only after layout; this makes sure it is noticed.
        self.adjustment.notify("upper");
    }
}
