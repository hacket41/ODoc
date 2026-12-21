use super::markdown;
use super::clamp::clamp;
use super::widgets::{button, clear, column, label, paragraph, row, scroller, swatch, when_seen};
use crate::app::{App, Event};
use agent_core::note::{Note, NoteKind};
use gtk::prelude::*;
use gtk::{gio, glib};
use std::cell::RefCell;
use std::path::Path;
use std::rc::Rc;

struct Library {
    app: Rc<App>,
    list: gio::ListStore,
    selection: gtk::SingleSelection,
    view: gtk::ListView,
    reader: gtk::Box,
    reader_scroll: gtk::ScrolledWindow,
    search: gtk::SearchEntry,
    filter: gtk::DropDown,
    /// Lowercase text to search in, in the order of the notes.
    haystacks: RefCell<Vec<String>>,
    /// What the reader shows, so that it is not laid out again for nothing.
    showing: RefCell<Option<Note>>,
}

/// One line of the list.
struct Line {
    title: String,
    kind: NoteKind,
    occurrences: u32,
}

pub fn build(app: &Rc<App>) -> gtk::Widget {
    let search = gtk::SearchEntry::builder().placeholder_text("Search notes").search_delay(60).build();
    let names: Vec<&str> = std::iter::once("All notes").chain(NoteKind::ALL.map(NoteKind::folder)).collect();
    let filter = gtk::DropDown::from_strings(&names);
    filter.update_property(&[gtk::accessible::Property::Label("Category")]);
    filter.set_halign(gtk::Align::Start);

    let list = gio::ListStore::new::<glib::BoxedAnyObject>();
    let selection = gtk::SingleSelection::builder().model(&list).autoselect(false).can_unselect(true).build();
    let view = gtk::ListView::builder()
        .model(&selection)
        .factory(&lines())
        .single_click_activate(true)
        .css_classes(["notes"])
        .build();

    let side = column(6);
    side.add_css_class("list-pane");
    side.set_size_request(270, -1);
    // Its labels expand; the column itself must not.
    side.set_hexpand(false);
    side.append(&search);
    side.append(&filter);
    // Directly in the scroller, so only the lines on screen exist.
    let list_scroll = scroller(&view);
    list_scroll.set_hexpand(false);
    side.append(&list_scroll);

    let reader = column(14);
    reader.add_css_class("page");
    let reader_scroll = scroller(&clamp(&reader, 780));
    let page = row(0);
    page.append(&side);
    page.append(&reader_scroll);

    let lib = Rc::new(Library {
        app: app.clone(),
        list,
        selection,
        view: view.clone(),
        reader,
        reader_scroll,
        search: search.clone(),
        filter: filter.clone(),
        haystacks: RefCell::default(),
        showing: RefCell::default(),
    });

    {
        let lib = lib.clone();
        filter.connect_selected_notify(move |_| lib.fill());
    }
    {
        let lib = lib.clone();
        search.connect_search_changed(move |_| lib.fill());
    }
    {
        let lib = lib.clone();
        view.connect_activate(move |_, at| {
            *lib.app.selected.borrow_mut() = lib.title_at(at);
            lib.read();
        });
    }
    {
        let search = search.clone();
        let find = gtk::ShortcutController::new();
        find.set_scope(gtk::ShortcutScope::Managed);
        find.add_shortcut(gtk::Shortcut::new(
            gtk::ShortcutTrigger::parse_string("<Control>f"),
            Some(gtk::CallbackAction::new(move |_, _| {
                search.grab_focus();
                glib::Propagation::Stop
            })),
        ));
        page.add_controller(find);
    }
    when_seen(app, &page, Event::Notes, move |_| lib.refresh());
    page.upcast()
}

/// Makes the widgets of a line once and fills them again as the list scrolls.
fn lines() -> gtk::SignalListItemFactory {
    let factory = gtk::SignalListItemFactory::new();
    factory.connect_setup(|_, item| {
        let Some(item) = item.downcast_ref::<gtk::ListItem>() else { return };
        let line = row(10);
        line.append(&swatch(NoteKind::Pattern));
        let name = label("", "item-title");
        name.set_ellipsize(gtk::pango::EllipsizeMode::End);
        name.set_hexpand(true);
        line.append(&name);
        line.append(&label("", "muted"));
        item.set_child(Some(&line));
    });
    factory.connect_bind(|_, item| {
        let Some(item) = item.downcast_ref::<gtk::ListItem>() else { return };
        let Some(note) = item.item().and_downcast::<glib::BoxedAnyObject>() else { return };
        let note = note.borrow::<Line>();
        let Some(mark) = item.child().and_then(|line| line.first_child()) else { return };
        mark.set_css_classes(&["swatch", note.kind.slug()]);
        let Some(name) = mark.next_sibling().and_downcast::<gtk::Label>() else { return };
        name.set_label(&note.title);
        name.set_tooltip_text(Some(&note.title));
        if let Some(times) = name.next_sibling().and_downcast::<gtk::Label>() {
            times.set_label(&if note.occurrences > 1 { format!("{}x", note.occurrences) } else { String::new() });
        }
    });
    factory
}

impl Library {
    fn title_at(&self, at: u32) -> Option<String> {
        let line = self.list.item(at).and_downcast::<glib::BoxedAnyObject>()?;
        let title = line.borrow::<Line>().title.clone();
        Some(title)
    }

    /// Takes in notes that changed.
    fn refresh(&self) {
        *self.haystacks.borrow_mut() = self
            .app
            .notes
            .borrow()
            .iter()
            .map(|n| format!("{}\n{}\n{}", n.title, n.tags.join(" "), n.content).to_lowercase())
            .collect();
        self.reveal_selected();
        self.fill();
        self.read();
    }

    /// Places of the notes that match the search and the category.
    fn matching(&self) -> Vec<usize> {
        let query = self.search.text().to_lowercase();
        let words: Vec<&str> = query.split_whitespace().collect();
        let kind = (self.filter.selected() as usize).checked_sub(1).map(|i| NoteKind::ALL[i]);
        let (notes, haystacks) = (self.app.notes.borrow(), self.haystacks.borrow());
        let fits = |(i, text): (usize, &String)| {
            let in_kind = kind.is_none_or(|k| notes.get(i).is_some_and(|n| n.kind == k));
            (in_kind && words.iter().all(|w| text.contains(w))).then_some(i)
        };
        haystacks.iter().enumerate().filter_map(fits).collect()
    }

    /// A note opened from elsewhere may be hidden by the search or the category.
    fn reveal_selected(&self) {
        let Some(title) = self.app.selected.borrow().clone() else { return };
        let at = self.app.notes.borrow().iter().position(|n| same(&n.title, &title));
        if at.is_some_and(|at| !self.matching().contains(&at)) {
            self.search.set_text("");
            self.filter.set_selected(0);
        }
    }

    fn fill(&self) {
        let matching = self.matching();
        let selected = self.app.selected.borrow().clone();
        let at = {
            let notes = self.app.notes.borrow();
            let lines: Vec<_> = matching
                .iter()
                .filter_map(|i| notes.get(*i))
                .map(|n| glib::BoxedAnyObject::new(Line { title: n.title.clone(), kind: n.kind, occurrences: n.occurrences }))
                .collect();
            self.list.splice(0, self.list.n_items(), &lines);
            matching.iter().position(|i| notes.get(*i).is_some_and(|n| selected.as_ref().is_some_and(|s| same(s, &n.title))))
        };
        self.selection.set_selected(at.map_or(gtk::INVALID_LIST_POSITION, |at| at as u32));
        if let Some(at) = at {
            self.view.scroll_to(at as u32, gtk::ListScrollFlags::NONE, None);
        }
    }

    fn read(&self) {
        let notes = self.app.notes.borrow();
        let selected = self.app.selected.borrow().clone();
        let note = selected.as_ref().and_then(|s| notes.iter().find(|n| same(&n.title, s)));
        if note.is_some() && note == self.showing.borrow().as_ref() {
            return;
        }
        if note.map(|n| &n.title) != self.showing.borrow().as_ref().map(|n| &n.title) {
            self.reader_scroll.vadjustment().set_value(0.0);
        }
        *self.showing.borrow_mut() = note.cloned();
        clear(&self.reader);
        let Some(note) = note else {
            let text = match (&selected, notes.is_empty()) {
                (_, true) => "No notes yet. Document a session and they appear here.",
                (Some(_), _) => "That note is not in the vault.",
                (None, _) => "Choose a note to read it.",
            };
            self.reader.append(&paragraph(text, "lead"));
            return;
        };

        let top = row(8);
        top.append(&swatch(note.kind));
        let mut about = format!("{}, {}", note.kind.folder(), note.created);
        if note.occurrences > 1 {
            about.push_str(&format!(", seen {} times", note.occurrences));
        }
        let about = label(&about, "muted");
        about.set_hexpand(true);
        about.set_ellipsize(gtk::pango::EllipsizeMode::End);
        top.append(&about);
        let open = button("Open in Obsidian", "quiet");
        let (app, file) = (self.app.clone(), format!("{}/{}.md", note.kind.folder(), note.title));
        open.connect_clicked(move |_| app.open_in_obsidian(Path::new(&file)));
        top.append(&open);
        self.reader.append(&top);

        self.reader.append(&paragraph(&note.title, "page-title"));
        let body = markdown::render(&self.app, &note.content);
        body.add_css_class("arrive");
        if !note.tags.is_empty() {
            let tags = note.tags.iter().map(|t| format!("#{t}")).collect::<Vec<_>>().join("  ");
            self.reader.append(&paragraph(&tags, "muted"));
        }
        self.reader.append(&body);
        if !note.links.is_empty() {
            let links = note.links.iter().map(|l| format!("- [[{l}]]")).collect::<Vec<_>>().join("\n");
            self.reader.append(&markdown::render(&self.app, &format!("## Related\n{links}")));
        }
    }
}

fn same(a: &str, b: &str) -> bool {
    a.to_lowercase() == b.to_lowercase()
}
