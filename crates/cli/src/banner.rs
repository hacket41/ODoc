//! The lettering shown when a conversation begins.

use unicode_width::UnicodeWidthStr;

const LETTERS: [&str; 6] = [
    " ██████╗ ██████╗",
    "██╔═══██╗██╔══██╗ ██████╗  ██████╗",
    "██║   ██║██║  ██║██╔═══██╗██╔════╝",
    "██║   ██║██║  ██║██║   ██║██║",
    "╚██████╔╝██████╔╝╚██████╔╝╚██████╗",
    " ╚═════╝ ╚═════╝  ╚═════╝  ╚═════╝",
];

/// Spaces before every line, as elsewhere in `odoc`.
const MARGIN: &str = "  ";

/// The lettering, for a terminal `width` columns wide. Empty when it would not fit:
/// the caller then shows the name in one line.
pub fn letters(width: usize) -> Vec<String> {
    let widest = LETTERS.iter().map(|l| l.width()).max().unwrap_or(0);
    if MARGIN.len() + widest > width {
        return vec![];
    }
    LETTERS.iter().map(|l| format!("{MARGIN}{l}")).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lettering_fits_the_terminal_or_is_left_out() {
        let wide = letters(80);
        assert_eq!(wide.len(), 6);
        assert!(wide.iter().all(|l| l.width() <= 80));
        assert!(letters(30).is_empty(), "too narrow for the lettering");
        let exact = MARGIN.len() + LETTERS.iter().map(|l| l.width()).max().unwrap();
        assert_eq!(letters(exact).len(), 6);
        assert!(letters(exact - 1).is_empty());
    }

    #[test]
    fn lettering_is_drawn_with_box_characters_only() {
        for line in LETTERS {
            assert!(line.chars().all(|c| c == ' ' || c == '█' || ('\u{2550}'..='\u{256C}').contains(&c)), "{line}");
        }
    }
}
