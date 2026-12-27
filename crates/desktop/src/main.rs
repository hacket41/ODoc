mod app;
mod theme;
mod ui;

use gtk::prelude::*;
use gtk::{glib, Application};

const APP_ID: &str = "dev.obsidianagent.app";

fn main() -> glib::ExitCode {
    let app = Application::builder().application_id(APP_ID).build();
    app.connect_activate(|gtk_app| match gtk_app.active_window() {
        Some(window) => window.present(),
        None => drop(ui::build(gtk_app)),
    });
    app.run()
}
