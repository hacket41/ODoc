//! Shows Markdown with plain GTK widgets: what notes and replies need, no more.

use crate::app::App;
use super::widgets::{clear, column, row};
use crate::theme::code_family;
use agent_core::plain::plain;
use gtk::glib::{self, markup_escape_text};
use gtk::pango;
use gtk::prelude::*;
use std::cell::{Cell, RefCell};
use std::rc::Rc;

pub fn render(app: &Rc<App>, text: &str) -> gtk::Box {
    let out = column(10);
    let mut prose: Vec<&str> = vec![];
    let mut code: Option<Vec<&str>> = None;

    for line in text.lines() {
        let trimmed = line.trim_start();
        if trimmed.starts_with("```") {
            match code.take() {
                Some(lines) => out.append(&code_block(&lines.join("\n"))),
                None => {
                    flush(app, &out, &mut prose);
                    code = Some(vec![]);
                }
            }
            continue;
        }
        if let Some(lines) = &mut code {
            lines.push(line);
            continue;
        }
        let level = trimmed.chars().take_while(|c| *c == '#').count();
        let bullet = ["- ", "* ", "+ "].iter().find_map(|b| trimmed.strip_prefix(b));
        if (1..=6).contains(&level) && trimmed[level..].starts_with(' ') {
            flush(app, &out, &mut prose);
            let l = rich_label(app, trimmed[level..].trim());
            l.add_css_class(if level <= 2 { "h2" } else { "h3" });
            out.append(&l);
        } else if let Some(item) = bullet {
            flush(app, &out, &mut prose);
            let r = row(10);
            r.set_margin_start(((line.len() - trimmed.len()) * 8).min(64) as i32);
            r.append(&gtk::Box::builder().valign(gtk::Align::Start).css_classes(["bullet"]).build());
            r.append(&rich_label(app, item));
            out.append(&r);
        } else if trimmed.is_empty() {
            flush(app, &out, &mut prose);
        } else {
            prose.push(line);
        }
    }
    if let Some(lines) = code {
        out.append(&code_block(&lines.join("\n")));
    }
    flush(app, &out, &mut prose);
    out
}

/// A reply that is still being written. Finished parts are laid out once and
/// left alone; only the part that is growing is drawn again.
pub struct Live {
    pub root: gtk::Box,
    app: Rc<App>,
    text: RefCell<String>,
    settled: Cell<usize>,
    growing: gtk::Box,
}

impl Live {
    pub fn new(app: &Rc<App>) -> Self {
        let (root, growing) = (column(10), column(10));
        root.append(&growing);
        Self { root, app: app.clone(), text: RefCell::default(), settled: Cell::new(0), growing }
    }

    pub fn push(&self, piece: &str) {
        self.text.borrow_mut().push_str(piece);
        let text = self.text.borrow();
        let start = self.settled.get();
        let end = start + settled(&text[start..]);
        if end > start {
            let done = render(&self.app, &plain(&text[start..end]));
            self.root.insert_child_after(&done, self.growing.prev_sibling().as_ref());
            self.settled.set(end);
        }
        clear(&self.growing);
        let rest = &text[end..];
        self.growing.set_visible(!rest.trim().is_empty());
        if !rest.trim().is_empty() {
            self.growing.append(&render(&self.app, &plain(rest)));
        }
    }

    pub fn text(&self) -> String {
        self.text.borrow().clone()
    }
}

/// Length of the part at the start of `text` that more text can't change.
fn settled(text: &str) -> usize {
    let (mut at, mut safe, mut fenced) = (0, 0, false);
    for line in text.split_inclusive('\n').filter(|l| l.ends_with('\n')) {
        at += line.len();
        let line = line.trim();
        let fence = line.starts_with("```");
        fenced ^= fence;
        // Lines of prose join up, so a paragraph is open until something ends it.
        let ends = fence || line.is_empty() || ["- ", "* ", "+ ", "#"].iter().any(|m| line.starts_with(m));
        if ends && !fenced {
            safe = at;
        }
    }
    safe
}

fn flush(app: &Rc<App>, out: &gtk::Box, prose: &mut Vec<&str>) {
    if !prose.is_empty() {
        out.append(&rich_label(app, &prose.join("\n")));
        prose.clear();
    }
}

fn code_block(code: &str) -> gtk::ScrolledWindow {
    let l = gtk::Label::builder().label(code).xalign(0.0).selectable(true).css_classes(["code"]).build();
    gtk::ScrolledWindow::builder()
        .child(&l)
        .vscrollbar_policy(gtk::PolicyType::Never)
        .css_classes(["code-block"])
        .build()
}

fn rich_label(app: &Rc<App>, text: &str) -> gtk::Label {
    let l = gtk::Label::builder()
        .use_markup(true)
        .label(inline(text, &markup_escape_text(&code_family(&app.config.borrow()))))
        .css_classes(["prose"])
        .xalign(0.0)
        .wrap(true)
        .wrap_mode(pango::WrapMode::WordChar)
        .selectable(true)
        .hexpand(true)
        .build();
    let app = app.clone();
    l.connect_activate_link(move |_, uri| {
        let title = uri.strip_prefix("note:").and_then(|t| glib::Uri::unescape_string(t, None));
        if let Some(title) = title {
            app.open_note(&title);
        }
        glib::Propagation::Stop
    });
    l
}

/// `code`, **bold** and [[links]] to Pango markup. Everything else is escaped.
fn inline(text: &str, code_font: &str) -> String {
    let mut out = String::new();
    let mut rest = text;
    while !rest.is_empty() {
        let spans = [("`", "`"), ("**", "**"), ("[[", "]]")];
        let next = spans
            .iter()
            .filter_map(|(open, close)| {
                let start = rest.find(open)?;
                let body = start + open.len();
                let len = rest[body..].find(close).filter(|l| *l > 0)?;
                Some((start, *open, &rest[body..body + len], body + len + close.len()))
            })
            .min_by_key(|s| s.0);
        let Some((start, open, body, end)) = next else { break };
        out.push_str(&markup_escape_text(&rest[..start]));
        match open {
            "`" => out.push_str(&format!("<span font_family=\"{code_font}\">{}</span>", markup_escape_text(body))),
            "**" => out.push_str(&format!("<b>{}</b>", inline(body, code_font))),
            _ => {
                let (target, shown) = body.split_once('|').unwrap_or((body, body));
                let target = target.split('#').next().unwrap_or(target);
                let href = glib::Uri::escape_string(target, None, false);
                out.push_str(&format!("<a href=\"note:{href}\">{}</a>", markup_escape_text(shown)));
            }
        }
        rest = &rest[end..];
    }
    out.push_str(&markup_escape_text(rest));
    out
}

#[cfg(test)]
mod tests {
    use super::settled;

    const CODE_FONT: &str = "Mono";

    fn inline(text: &str) -> String {
        super::inline(text, CODE_FONT)
    }

    #[test]
    fn markup_is_escaped_and_balanced() {
        let code = format!("a &lt; b &amp; <span font_family=\"{CODE_FONT}\">x&lt;T&gt;</span>");
        assert_eq!(inline("a < b & `x<T>`"), code);
        assert_eq!(inline("**see [[A & B|it]]**"), "<b>see <a href=\"note:A%20%26%20B\">it</a></b>");
        assert_eq!(inline("2 ** 3 and ` alone"), "2 ** 3 and ` alone");
    }

    #[test]
    fn any_input_gives_valid_markup() {
        for text in ["**`a**b`", "[[`x]]`", "`**`**", "[[a**b]]**", "****", "é**ü**`ß`"] {
            assert!(gtk::pango::parse_markup(&inline(text).replace("<a href", "<span font").replace("</a>", "</span>"), '\0').is_ok(), "{text}");
        }
    }

    #[test]
    fn only_finished_parts_settle() {
        assert_eq!(settled("Still going"), 0);
        assert_eq!(settled("One\nparagraph\n\nnext"), 15);
        assert_eq!(settled("- a\n- b"), 4);
        assert_eq!(settled("```\ncode\n\nmore"), 0);
        assert_eq!(settled("```\ncode\n```\nafter"), 13);
    }
}
