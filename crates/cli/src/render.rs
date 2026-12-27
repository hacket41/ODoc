//! Markdown in the terminal, written while it is still coming in.
//!
//! Rows that can't change any more are printed for good. Only the last one is
//! drawn again, so there is no flicker and the scrollback stays clean.

use agent_core::plain::plain;
use std::io::{self, Write};
use unicode_width::UnicodeWidthChar;

const MARGIN: &str = "  ";

#[derive(Clone, Copy, PartialEq, Eq, Default)]
struct Look {
    bold: bool,
    dim: bool,
    code: bool,
    link: bool,
}

impl Look {
    fn escape(self) -> String {
        let mut out = String::from("\x1b[0");
        for (on, code) in [(self.bold, ";1"), (self.dim, ";2"), (self.code, ";36"), (self.link, ";4")] {
            if on {
                out.push_str(code);
            }
        }
        out + "m"
    }
}

type Text = Vec<(char, Look)>;

pub struct Markdown<W: Write> {
    out: W,
    width: usize,
    color: bool,
    /// The source line that is growing, and how many of its rows are final.
    line: String,
    printed: usize,
    fenced: bool,
}

impl<W: Write> Markdown<W> {
    pub fn new(out: W, width: usize, color: bool) -> Self {
        Self { out, width: width.clamp(20, 100), color, line: String::new(), printed: 0, fenced: false }
    }

    pub fn push(&mut self, text: &str) -> io::Result<()> {
        for piece in text.split_inclusive('\n') {
            match piece.strip_suffix('\n') {
                Some(end) => {
                    self.line.push_str(end);
                    self.end_line()?;
                }
                None => {
                    self.line.push_str(piece);
                    self.draw(false)?;
                }
            }
        }
        self.out.flush()
    }

    pub fn finish(&mut self) -> io::Result<()> {
        if !self.line.is_empty() {
            self.end_line()?;
        }
        self.out.flush()
    }

    fn end_line(&mut self) -> io::Result<()> {
        if self.line.trim_start().starts_with("```") {
            self.fenced = !self.fenced;
            write!(self.out, "\r\x1b[K")?;
        } else {
            self.draw(true)?;
        }
        self.line.clear();
        self.printed = 0;
        Ok(())
    }

    fn draw(&mut self, done: bool) -> io::Result<()> {
        let rows = self.rows(done);
        let last = rows.len().saturating_sub(1);
        for (i, row) in rows.iter().enumerate().skip(self.printed) {
            write!(self.out, "\r\x1b[K")?;
            self.write_row(row)?;
            if i < last || done {
                write!(self.out, "\r\n")?;
                self.printed = i + 1;
            }
        }
        Ok(())
    }

    fn write_row(&mut self, row: &Text) -> io::Result<()> {
        if !row.is_empty() {
            write!(self.out, "{MARGIN}")?;
        }
        let mut now = Look::default();
        for (c, look) in row {
            if self.color && *look != now {
                write!(self.out, "{}", look.escape())?;
                now = *look;
            }
            write!(self.out, "{c}")?;
        }
        if now != Look::default() {
            write!(self.out, "\x1b[0m")?;
        }
        Ok(())
    }

    fn rows(&self, done: bool) -> Vec<Text> {
        let width = self.width - MARGIN.len();
        if self.fenced {
            // Half a fence is not code.
            if !done && !self.line.trim().is_empty() && "```".starts_with(self.line.trim()) {
                return vec![vec![]];
            }
            let look = Look { code: true, ..Look::default() };
            let code = self.line.replace('\t', "    ");
            return cut(code.chars().filter(|c| !c.is_control()).map(|c| (c, look)).collect(), width);
        }
        let line = plain(&self.line);
        let trimmed = line.trim_start();
        if !done && (trimmed.starts_with('`') && "```".starts_with(trimmed.get(..3).unwrap_or(trimmed))) {
            return vec![vec![]];
        }
        let indent = (line.len() - trimmed.len()).min(12);
        let level = trimmed.chars().take_while(|c| *c == '#').count();
        if level > 0 && level <= 6 {
            match trimmed[level..].strip_prefix(' ') {
                Some(title) => return wrap(spans(title.trim(), Look { bold: true, ..Look::default() }, done), width, 0),
                None if !done && trimmed.len() == level => return vec![vec![]],
                None => {}
            }
        }
        if let Some(quote) = trimmed.strip_prefix('>') {
            let mut text = vec![('|', Look { dim: true, ..Look::default() }), (' ', Look::default())];
            text.extend(spans(quote.trim_start(), Look { dim: true, ..Look::default() }, done));
            return wrap(text, width, 2);
        }
        let (mark, rest) = list_mark(trimmed);
        // "-" may become a bullet or a rule; wait for the next letter.
        if !done && mark.is_empty() && matches!(trimmed, "-" | "*" | "+") {
            return vec![vec![]];
        }
        let quiet = Look { dim: true, ..Look::default() };
        let mut text: Text = " ".repeat(indent).chars().chain(mark.chars()).map(|c| (c, quiet)).collect();
        let hang = text.len();
        text.extend(spans(rest, Look::default(), done));
        wrap(text, width, hang)
    }
}

/// `- ` or `1. ` at the start of an item, and the rest.
fn list_mark(line: &str) -> (String, &str) {
    for bullet in ["- ", "* ", "+ "] {
        if let Some(rest) = line.strip_prefix(bullet) {
            return ("- ".into(), rest);
        }
    }
    let digits = line.chars().take_while(char::is_ascii_digit).count();
    match line[digits..].strip_prefix(". ") {
        Some(rest) if (1..=3).contains(&digits) => (line[..digits + 2].into(), rest),
        _ => (String::new(), line),
    }
}

/// Takes out the marks for bold, code and links. A mark that is still open
/// counts to the end, so that closing it moves nothing.
fn spans(text: &str, base: Look, done: bool) -> Text {
    let text = if done { text } else { text.trim_end_matches(['*', '`', '[', ']']) };
    let mut out = vec![];
    let mut look = base;
    let mut rest = text;
    while let Some(c) = rest.chars().next() {
        let opens = |mark: &str| rest.strip_prefix(mark).is_some_and(|r| r.starts_with(|c: char| !c.is_whitespace()));
        if look.code {
            if c == '`' {
                look.code = false;
                rest = &rest[1..];
                continue;
            }
        } else if c == '`' && opens("`") {
            look.code = true;
            rest = &rest[1..];
            continue;
        } else if rest.starts_with("**") && (look.bold != base.bold || opens("**")) {
            look.bold = !look.bold || base.bold;
            rest = &rest[2..];
            continue;
        } else if !look.link && opens("[[") {
            look.link = true;
            rest = &rest[2..];
            continue;
        } else if look.link && rest.starts_with("]]") {
            look.link = false;
            rest = &rest[2..];
            continue;
        }
        if !c.is_control() {
            out.push((c, look));
        }
        rest = &rest[c.len_utf8()..];
    }
    out
}

fn cells(text: &[(char, Look)]) -> usize {
    text.iter().map(|(c, _)| c.width().unwrap_or(0)).sum()
}

/// Breaks between words. Rows after the first start `hang` cells in.
fn wrap(text: Text, width: usize, hang: usize) -> Vec<Text> {
    let mut rows: Vec<Text> = vec![vec![]];
    let mut used = 0;
    for word in text.split_inclusive(|(c, _)| *c == ' ') {
        let bare = cells(word) - usize::from(word.last().is_some_and(|(c, _)| *c == ' '));
        if used + bare > width && used > hang {
            rows.push(vec![(' ', Look::default()); hang]);
            used = hang;
        }
        for &(c, look) in word {
            let w = c.width().unwrap_or(0);
            if used + w > width {
                // A space at the edge is dropped; a word longer than a row is cut.
                if c == ' ' {
                    continue;
                }
                rows.push(vec![(' ', Look::default()); hang]);
                used = hang;
            }
            rows.last_mut().expect("there is always a row").push((c, look));
            used += w;
        }
    }
    rows
}

/// Breaks anywhere, for code.
fn cut(text: Text, width: usize) -> Vec<Text> {
    let mut rows: Vec<Text> = vec![vec![]];
    let mut used = 0;
    for (c, look) in text {
        let w = c.width().unwrap_or(0);
        if used + w > width {
            rows.push(vec![]);
            used = 0;
        }
        rows.last_mut().expect("there is always a row").push((c, look));
        used += w;
    }
    rows
}

#[cfg(test)]
mod tests {
    use super::*;

    const REPLY: &str = "Intro with **bold words** and `code` near [[A note]], long enough to need another row.\n\n\
## A heading\n- first item that is also long enough to wrap onto a second row here\n- **b** `c`\n12. twelve\n\
> quoted\n```rust\nlet x = 1; // a line of code that is longer than the terminal is wide\n\nend\n```\n2 ** 3 and a ` alone\nlast **open";

    /// What a terminal shows after `bytes`, without styles.
    fn screen(bytes: &[u8]) -> Vec<String> {
        let text = String::from_utf8(bytes.to_vec()).unwrap();
        let mut lines = vec![String::new()];
        let mut chars = text.chars();
        while let Some(c) = chars.next() {
            match c {
                '\n' => lines.push(String::new()),
                '\r' => {
                    // Always followed by a clear or a new line.
                    if chars.as_str().starts_with("\x1b[K") {
                        lines.last_mut().unwrap().clear();
                    }
                }
                '\x1b' => while !chars.next().unwrap().is_ascii_alphabetic() {},
                c => lines.last_mut().unwrap().push(c),
            }
        }
        lines
    }

    fn render(pieces: &[String]) -> Vec<String> {
        let mut out = vec![];
        let mut md = Markdown::new(&mut out, 44, true);
        pieces.iter().for_each(|p| md.push(p).unwrap());
        md.finish().unwrap();
        screen(&out)
    }

    #[test]
    fn looks_the_same_however_it_arrives() {
        let whole = render(&[REPLY.to_string()]);
        let chars: Vec<char> = REPLY.chars().collect();
        for size in [1, 2, 3, 7, 20] {
            let pieces: Vec<String> = chars.chunks(size).map(|c| c.iter().collect()).collect();
            assert_eq!(render(&pieces), whole, "in pieces of {size}");
        }
    }

    #[test]
    fn marks_become_styles_and_rows_fit() {
        let shown = render(&[REPLY.to_string()]);
        assert!(shown[0].starts_with("  Intro with bold words and code near A"));
        assert!(shown.iter().all(|l| l.chars().count() <= 44), "{shown:#?}");
        assert!(shown.contains(&"  A heading".to_string()) && shown.contains(&"  12. twelve".to_string()));
        assert!(!shown.iter().any(|l| l.contains("```")));
        assert!(shown.contains(&"  2 ** 3 and a ` alone".to_string()));
        let second = shown.iter().position(|l| l.starts_with("  - first")).unwrap() + 1;
        assert!(shown[second].starts_with("    "), "items hang");
    }

    #[test]
    fn a_model_cannot_send_control_codes() {
        let mut out = vec![];
        let mut md = Markdown::new(&mut out, 44, false);
        md.push("a\x1b]0;title\x07b\n```\n\x1b[2J\n```\n").unwrap();
        md.finish().unwrap();
        let text = String::from_utf8(out).unwrap();
        assert!(!text.contains("\x1b]") && !text.contains("\x1b[2J") && !text.contains('\x07'));
    }
}
