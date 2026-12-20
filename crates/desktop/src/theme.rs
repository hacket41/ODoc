//! Colours, stylesheet and the painted backdrop.

use gtk::cairo::{Context, LinearGradient};
use gtk::{gdk, CssProvider};
use std::f64::consts::TAU;

const DARK: &str = "
@define-color bg #0b0705;
@define-color shell rgba(20, 13, 9, 0.88);
@define-color surface #21160f;
@define-color raised #2e1f16;
@define-color line #42301f;
@define-color text #f3e7d3;
@define-color muted #b09a80;
@define-color accent #e09a55;
@define-color on_accent #1b0f07;
";

const LIGHT: &str = "
@define-color bg #ead9bd;
@define-color shell rgba(250, 243, 229, 0.90);
@define-color surface #fffaf0;
@define-color raised #f0e3cb;
@define-color line #dac6a5;
@define-color text #2a1a10;
@define-color muted #6f5842;
@define-color accent #8c4a1c;
@define-color on_accent #fff8ea;
";

pub fn apply(provider: &CssProvider, light: bool) {
    let palette = if light { LIGHT } else { DARK };
    provider.load_from_string(&format!("{palette}{}", include_str!("../style/app.css")));
    if let Some(settings) = gtk::Settings::default() {
        settings.set_gtk_application_prefer_dark_theme(!light);
    }
}

pub fn install() -> CssProvider {
    let provider = CssProvider::new();
    gtk::style_context_add_provider_for_display(
        &gdk::Display::default().expect("no display available"),
        &provider,
        gtk::STYLE_PROVIDER_PRIORITY_APPLICATION,
    );
    provider
}

pub fn rgb(hex: &str) -> (f64, f64, f64) {
    let v = u32::from_str_radix(hex.trim_start_matches('#'), 16).unwrap_or_default();
    let part = |shift: u32| f64::from((v >> shift) & 255) / 255.0;
    (part(16), part(8), part(0))
}

struct Ribbon {
    /// Height of the crest, as a share of the window.
    y: f64,
    swing: f64,
    waves: f64,
    phase: f64,
    from: &'static str,
    to: &'static str,
}

const fn ribbon(y: f64, swing: f64, waves: f64, phase: f64, from: &'static str, to: &'static str) -> Ribbon {
    Ribbon { y, swing, waves, phase, from, to }
}

const DARK_RIBBONS: [Ribbon; 5] = [
    ribbon(0.02, 0.10, 1.1, 0.4, "#1c110b", "#4b2a16"),
    ribbon(0.30, 0.13, 0.9, 2.2, "#7a3f1c", "#1a0f09"),
    ribbon(0.52, 0.15, 1.2, 3.6, "#140b07", "#3a2012"),
    ribbon(0.76, 0.12, 1.0, 5.1, "#24140c", "#a35a28"),
    ribbon(0.93, 0.07, 1.4, 0.9, "#0b0705", "#23130b"),
];

const LIGHT_RIBBONS: [Ribbon; 5] = [
    ribbon(0.02, 0.10, 1.1, 0.4, "#f3e6cd", "#e2c79c"),
    ribbon(0.30, 0.13, 0.9, 2.2, "#cf9f6b", "#f1e2c6"),
    ribbon(0.52, 0.15, 1.2, 3.6, "#f6ecd8", "#e0c39a"),
    ribbon(0.76, 0.12, 1.0, 5.1, "#e9d4af", "#b87a48"),
    ribbon(0.93, 0.07, 1.4, 0.9, "#f3e6cd", "#e6cfa8"),
];

/// Layered waves, each lit along its crest.
pub fn paint_backdrop(cr: &Context, w: f64, h: f64, light: bool) {
    let (r, g, b) = rgb(if light { "#ead9bd" } else { "#0b0705" });
    cr.set_source_rgb(r, g, b);
    let _ = cr.paint();

    for ribbon in if light { &LIGHT_RIBBONS } else { &DARK_RIBBONS } {
        let crest = |x: f64| {
            let t = x / w * TAU * ribbon.waves + ribbon.phase;
            h * (ribbon.y + ribbon.swing * (t.sin() * 0.7 + (t * 0.5 + 1.0).cos() * 0.3))
        };
        let trace = || {
            cr.new_path();
            let steps = 64;
            for i in 0..=steps {
                let x = w * f64::from(i) / f64::from(steps);
                cr.line_to(x, crest(x));
            }
        };
        let fill = LinearGradient::new(0.0, h * (ribbon.y - ribbon.swing), w, h * (ribbon.y + 0.35));
        let (r, g, b) = rgb(ribbon.from);
        fill.add_color_stop_rgb(0.0, r, g, b);
        let (r, g, b) = rgb(ribbon.to);
        fill.add_color_stop_rgb(1.0, r, g, b);
        trace();
        cr.line_to(w, h);
        cr.line_to(0.0, h);
        cr.close_path();
        let _ = cr.set_source(&fill);
        let _ = cr.fill();

        trace();
        let (r, g, b) = rgb(if light { "#fff6e2" } else { "#e09a55" });
        cr.set_source_rgba(r, g, b, if light { 0.7 } else { 0.28 });
        cr.set_line_width(1.2);
        let _ = cr.stroke();
    }
}
