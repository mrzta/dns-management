//! Opening the app twice shows the same window. Apps usually reserve a name on the desktop for this, but the Snap Store
//! only allows that after a review. A locked file does the same, in the folder that only this app and this person can use.
use gtk::gio;
use gtk::glib;
use gtk::prelude::*;
use std::fs::{self, File};
use std::path::{Path, PathBuf};

pub struct Turn {
    /// Locked for as long as the app runs, however it ends.
    _lock: Option<File>,
    note: PathBuf,
}

/// The first one gets its turn. A later one leaves a note for the first, and has nothing left to do.
pub fn first(pretend: bool) -> Option<Turn> {
    let folder = std::env::var_os("XDG_RUNTIME_DIR").map_or_else(glib::user_runtime_dir, PathBuf::from);
    let _ = fs::create_dir_all(&folder);
    // What the desktop gives a program that was just started, so that its window may come to the front.
    let token = ["XDG_ACTIVATION_TOKEN", "DESKTOP_STARTUP_ID"].iter().find_map(|n| std::env::var(n).ok()).unwrap_or_default();
    take(&folder, if pretend { "opsdesk-ns-pretend" } else { "opsdesk-ns" }, &token)
}

fn take(folder: &Path, name: &str, token: &str) -> Option<Turn> {
    let note = folder.join(format!("{name}.open"));
    // Without a place for the lock, two windows are better than none.
    let Ok(lock) = File::create(folder.join(format!("{name}.lock"))) else { return Some(Turn { _lock: None, note }) };
    match lock.try_lock() {
        Err(fs::TryLockError::WouldBlock) => {
            let draft = folder.join(format!("{name}.{}", std::process::id()));
            let left = fs::write(&draft, token).and_then(|()| fs::rename(&draft, &note));
            left.is_err().then_some(Turn { _lock: None, note })
        }
        _ => {
            let _ = fs::remove_file(&note);
            Some(Turn { _lock: Some(lock), note })
        }
    }
}

impl Turn {
    /// Shows the window whenever the app is started again.
    pub fn watch(self, application: &adw::Application) {
        let Ok(monitor) = gio::File::for_path(&self.note).monitor_file(gio::FileMonitorFlags::WATCH_MOVES, gio::Cancellable::NONE) else { return };
        let application = application.clone();
        // The monitor and the lock live as long as the app.
        let monitor_too = monitor.clone();
        monitor.connect_changed(move |_, _, _, _| {
            // Both as a whole: with only the note in here, the lock would already be gone.
            let (turn, _) = (&self, &monitor_too);
            let Ok(token) = fs::read_to_string(&turn.note) else { return };
            let _ = fs::remove_file(&turn.note);
            if let Some(window) = application.windows().first() {
                if !token.is_empty() {
                    window.set_startup_id(&token);
                }
                window.present();
            }
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_first_gets_a_turn() {
        let folder = std::env::temp_dir().join(format!("opsdesk-ns-turn-{}", std::process::id()));
        fs::create_dir_all(&folder).unwrap();
        let first = take(&folder, "test", "").expect("the first one opens");
        assert!(take(&folder, "test", "token").is_none(), "the second one leaves");
        assert_eq!(fs::read_to_string(&first.note).unwrap(), "token", "and says that it was there");
        assert!(take(&folder, "another", "").is_some());
        drop(first);
        let again = take(&folder, "test", "").expect("it opens again after the first one ended");
        assert!(!again.note.exists(), "an old note doesn't count");
        drop(again);
        fs::remove_dir_all(&folder).unwrap();
    }
}
