//! OpsDesk NS for Ubuntu: the same Rust core as the Windows and Android apps, in a GNOME window.
mod accounts;
mod app;
mod dialogs;
mod explore;
mod history;
mod keyring;
mod overview;
mod session;
mod shown;
mod single;
mod start;
mod ui;
mod vault;
mod zone;

use adw::prelude::*;
use gtk::{gio, glib};

pub const ID: &str = "tools.opsdesk.ns";
pub const VERSION: &str = match option_env!("OPSDESK_NS_VERSION") {
    Some(version) => version,
    None => concat!(env!("CARGO_PKG_VERSION"), "-dev"),
};

fn main() -> glib::ExitCode {
    // For the automated tests: pretend accounts, away from the person's own ones.
    let pretend = std::env::args().any(|a| a == "--pretend");
    let Some(turn) = single::first(pretend) else { return glib::ExitCode::SUCCESS };
    let turn = std::cell::RefCell::new(Some(turn));
    let app = adw::Application::builder().application_id(ID).flags(gio::ApplicationFlags::NON_UNIQUE).build();
    glib::set_application_name("OpsDesk NS");
    app.connect_startup(|app| {
        ui::style();
        for (action, keys) in app::SHORTCUTS.iter().map(|s| (s.0, s.1)) {
            app.set_accels_for_action(action, &[keys]);
        }
    });
    app.connect_activate(move |app| {
        app::App::open(app, pretend);
        if let Some(turn) = turn.take() {
            turn.watch(app);
        }
    });
    app.run_with_args::<&str>(&[])
}
