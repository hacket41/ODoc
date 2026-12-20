mod app;
mod config;
mod theme;
mod ui;

use config::APP_ID;
use gtk::prelude::*;
use gtk::{glib, Application};

fn main() -> glib::ExitCode {
    let app = Application::builder().application_id(APP_ID).build();
    app.connect_activate(|gtk_app| match gtk_app.active_window() {
        Some(window) => window.present(),
        None => ui::build(gtk_app),
    });
    app.run()
}
