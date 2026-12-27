//! Colours, fonts and the stylesheet.

use agent_core::note::NoteKind;
use engine::Settings;
use gtk::{gdk, CssProvider};

const DARK: &str = "
@define-color bg #131312;
@define-color surface #1b1b19;
@define-color raised #262624;
@define-color line #2b2b28;
@define-color text #ecebe6;
@define-color muted #98968e;
@define-color accent #e0a066;
@define-color on_text #131312;
";

const LIGHT: &str = "
@define-color bg #fcfcfa;
@define-color surface #f4f3ef;
@define-color raised #eae8e2;
@define-color line #e4e2dc;
@define-color text #1d1c19;
@define-color muted #67645c;
@define-color accent #94501f;
@define-color on_text #fcfcfa;
";

pub const TEXT_FONTS: &str = "\"Adwaita Sans\", \"Inter\", \"Cantarell\", \"Noto Sans\", sans-serif";
const CODE_FONTS: &str = "\"JetBrainsMono Nerd Font\", \"JetBrains Mono\", \"Adwaita Mono\", monospace";
pub const TEXT_SIZE: u32 = 14;

/// The stylesheet, the fonts, and the stock GTK theme underneath.
///
/// A theme in `~/.config/gtk-4.0/gtk.css` outranks what an app normally loads,
/// and a dark one made light mode unreadable. All sheets go above it.
pub struct Theme {
    base: CssProvider,
    own: CssProvider,
    fonts: CssProvider,
}

impl Theme {
    pub fn install() -> Self {
        let theme = Self { base: CssProvider::new(), own: CssProvider::new(), fonts: CssProvider::new() };
        let display = gdk::Display::default().expect("no display available");
        for (provider, above) in [(&theme.base, 1), (&theme.own, 2), (&theme.fonts, 3)] {
            gtk::style_context_add_provider_for_display(&display, provider, gtk::STYLE_PROVIDER_PRIORITY_USER + above);
        }
        theme
    }

    pub fn apply_colors(&self, light: bool) {
        if let Some(settings) = gtk::Settings::default() {
            settings.set_gtk_application_prefer_dark_theme(!light);
        }
        self.base.load_named("Default", (!light).then_some("dark"));
        let palette = if light { LIGHT } else { DARK };
        let kinds: String =
            NoteKind::ALL.iter().map(|k| format!("@define-color {} {};\n", k.slug(), kind_color(*k, light))).collect();
        self.own.load_from_string(&format!("{palette}{kinds}{}", include_str!("../style/app.css")));
    }

    /// Apart from the colours, so a new font does not reload everything.
    pub fn apply_fonts(&self, settings: &Settings) {
        self.fonts.load_from_string(&font_css(settings));
    }
}

fn font_css(settings: &Settings) -> String {
    let family = |chosen: &Option<String>, fallback: &str| match chosen {
        Some(name) => format!("\"{}\", {fallback}", name.replace(['"', '\\', '\n'], "")),
        None => fallback.to_string(),
    };
    format!(
        "window, tooltip {{ font-family: {}; font-size: {}px; }}\n.code {{ font-family: {}; }}\n",
        family(&settings.font, TEXT_FONTS),
        settings.text_size.unwrap_or(TEXT_SIZE).clamp(10, 28),
        family(&settings.code_font, CODE_FONTS),
    )
}

/// The font for `code` inside a paragraph.
pub fn code_family(settings: &Settings) -> String {
    settings.code_font.clone().unwrap_or_else(|| "JetBrainsMono Nerd Font, JetBrains Mono, Adwaita Mono, monospace".into())
}

/// Category colours. The ones from `NoteKind` are too pale on a light page.
pub fn kind_color(kind: NoteKind, light: bool) -> &'static str {
    if !light {
        return kind.color();
    }
    match kind {
        NoteKind::Pattern => "#5b7532",
        NoteKind::Error => "#b83f26",
        NoteKind::Lesson => "#a86f08",
        NoteKind::Summary => "#3f746d",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_font_name_cannot_break_the_stylesheet() {
        let css = font_css(&Settings { font: Some("Bad\"; } * { color: red".into()), text_size: Some(900), ..Settings::default() });
        assert!(css.starts_with("window, tooltip { font-family: \"Bad; } * { color: red\", \"Adwaita Sans\""), "{css}");
        assert!(css.contains("font-size: 28px"));
    }
}
