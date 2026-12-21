use super::markdown;
use super::widgets::{button, clear, column, label, paragraph, row, scroller, swatch};
use crate::app::{App, Event};
use agent_core::note::{Note, NoteKind};
use gtk::prelude::*;
use std::cell::{Cell, RefCell};
use std::path::Path;
use std::rc::Rc;

struct Library {
    app: Rc<App>,
    list: gtk::ListBox,
    reader: gtk::Box,
    search: gtk::SearchEntry,
    filter: Cell<Option<NoteKind>>,
    tabs: Vec<(Option<NoteKind>, gtk::ToggleButton)>,
    /// Titles in the order the list shows them.
    shown: RefCell<Vec<String>>,
}

pub fn build(app: &Rc<App>) -> gtk::Widget {
    let search = gtk::SearchEntry::builder().placeholder_text("Search notes").build();
    let list = gtk::ListBox::builder().css_classes(["notes"]).build();

    let tabs_box = column(2);
    let mut tabs: Vec<(Option<NoteKind>, gtk::ToggleButton)> = vec![];
    for kind in std::iter::once(None).chain(NoteKind::ALL.map(Some)) {
        let tab = gtk::ToggleButton::builder().css_classes(["nav", "small"]).active(kind.is_none()).build();
        if let Some((_, first)) = tabs.first() {
            tab.set_group(Some(first));
        }
        tabs_box.append(&tab);
        tabs.push((kind, tab));
    }

    let side = column(12);
    side.add_css_class("list-pane");
    side.set_size_request(290, -1);
    // Its labels expand; the column itself must not.
    side.set_hexpand(false);
    side.append(&search);
    side.append(&tabs_box);
    let list_scroll = scroller(&list);
    list_scroll.set_hexpand(false);
    side.append(&list_scroll);

    let reader = column(14);
    reader.add_css_class("reading");
    let page = row(0);
    page.append(&side);
    page.append(&scroller(&reader));

    let lib = Rc::new(Library {
        app: app.clone(),
        list: list.clone(),
        reader,
        search: search.clone(),
        filter: Cell::new(None),
        tabs,
        shown: RefCell::default(),
    });

    for (kind, tab) in &lib.tabs {
        let (weak, kind) = (Rc::downgrade(&lib), *kind);
        tab.connect_toggled(move |t| {
            if let Some(lib) = weak.upgrade().filter(|_| t.is_active()) {
                lib.filter.set(kind);
                lib.refresh();
            }
        });
    }
    {
        let lib = lib.clone();
        search.connect_search_changed(move |_| lib.refresh());
    }
    {
        let lib = lib.clone();
        list.connect_row_activated(move |_, row| {
            let title = lib.shown.borrow().get(row.index() as usize).cloned();
            *lib.app.selected.borrow_mut() = title;
            lib.read();
        });
    }
    lib.refresh();
    app.listen(move |_, event| {
        if event == Event::Notes {
            lib.reveal_selected();
            lib.refresh();
        }
    });
    page.upcast()
}

impl Library {
    /// A note opened from elsewhere may be hidden by the search or the tab.
    fn reveal_selected(&self) {
        let Some(title) = self.app.selected.borrow().clone() else { return };
        let notes = self.app.notes.borrow();
        let hidden = notes.iter().any(|n| same(&n.title, &title) && !self.matches(n));
        drop(notes);
        if hidden {
            self.search.set_text("");
            self.tabs[0].1.set_active(true);
        }
    }

    fn matches(&self, note: &Note) -> bool {
        let query = self.search.text().to_lowercase();
        let in_tab = self.filter.get().is_none_or(|k| k == note.kind);
        in_tab
            && query.split_whitespace().all(|w| {
                note.title.to_lowercase().contains(w)
                    || note.tags.iter().any(|t| t.contains(w))
                    || note.content.to_lowercase().contains(w)
            })
    }

    fn refresh(&self) {
        let notes = self.app.notes.borrow();
        for (kind, tab) in &self.tabs {
            let count = notes.iter().filter(|n| kind.is_none_or(|k| k == n.kind)).count();
            let line = row(10);
            if let Some(kind) = kind {
                line.append(&swatch(*kind));
            }
            let name = label(kind.map_or("All notes", NoteKind::folder), "nav-label");
            name.set_hexpand(true);
            line.append(&name);
            line.append(&label(&count.to_string(), "muted"));
            tab.set_child(Some(&line));
        }

        while let Some(row) = self.list.row_at_index(0) {
            self.list.remove(&row);
        }
        let mut shown = vec![];
        let selected = self.app.selected.borrow().clone();
        for note in notes.iter().filter(|n| self.matches(n)) {
            let line = row(10);
            line.append(&swatch(note.kind));
            let name = label(&note.title, "item-title");
            name.set_ellipsize(gtk::pango::EllipsizeMode::End);
            name.set_tooltip_text(Some(&note.title));
            name.set_hexpand(true);
            line.append(&name);
            if note.occurrences > 1 {
                line.append(&label(&format!("{} times", note.occurrences), "muted"));
            }
            let item = gtk::ListBoxRow::builder().child(&line).build();
            self.list.append(&item);
            if selected.as_ref().is_some_and(|s| same(s, &note.title)) {
                self.list.select_row(Some(&item));
            }
            shown.push(note.title.clone());
        }
        *self.shown.borrow_mut() = shown;
        drop(notes);
        self.read();
    }

    fn read(&self) {
        clear(&self.reader);
        let notes = self.app.notes.borrow();
        let selected = self.app.selected.borrow().clone();
        let note = selected.as_ref().and_then(|s| notes.iter().find(|n| same(&n.title, s)));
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
        let open = button("Open in Obsidian", "secondary");
        let (app, file) = (self.app.clone(), format!("{}/{}.md", note.kind.folder(), note.title));
        open.connect_clicked(move |_| app.open_in_obsidian(Path::new(&file)));
        top.append(&open);
        self.reader.append(&top);

        self.reader.append(&paragraph(&note.title, "page-title"));
        if !note.tags.is_empty() {
            let tags = note.tags.iter().map(|t| format!("#{t}")).collect::<Vec<_>>().join("  ");
            self.reader.append(&paragraph(&tags, "muted"));
        }
        self.reader.append(&markdown::render(&self.app, &note.content));
        if !note.links.is_empty() {
            let links = note.links.iter().map(|l| format!("- [[{l}]]")).collect::<Vec<_>>().join("\n");
            self.reader.append(&markdown::render(&self.app, &format!("## Related\n{links}")));
        }
    }
}

fn same(a: &str, b: &str) -> bool {
    a.to_lowercase() == b.to_lowercase()
}
