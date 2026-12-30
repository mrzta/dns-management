//! Keeps the Cloudflare keys, encrypted with the secret from the person's keyring.
use dnscore::protect;
use gtk::glib;
use serde_json::{Value, json};
use std::path::{Path, PathBuf};

/// A saved Cloudflare key, with the name and colour shown for it.
#[derive(Clone, PartialEq)]
pub struct Account {
    /// Picks the folder for its history and copies.
    pub id: String,
    pub name: String,
    pub email: Option<String>,
    pub key: String,
    pub colour: usize,
}

/// The folder for history and copies while the keyring doesn't work.
const UNSAVED: &str = "unsaved";

pub struct Vault {
    folder: PathBuf,
    pub accounts: Vec<Account>,
    last: String,
    pub pretend: bool,
    /// What the person should know about their saved keys.
    pub problem: Option<String>,
    /// Without the keyring no key is written down, as it couldn't be read again.
    pub memory_only: bool,
    /// Why the keyring didn't work, in its own words.
    pub why: Option<String>,
}

impl Vault {
    /// Knows nothing yet: `unlock` reads what was saved.
    pub fn new(pretend: bool) -> Self {
        // A snap's common folder stays the same with every update.
        let home = std::env::var_os("SNAP_USER_COMMON").map_or_else(|| glib::user_data_dir().join("opsdesk-ns"), PathBuf::from);
        let folder = if pretend { home.join("pretend") } else { home };
        let vault = Self { folder, accounts: Vec::new(), last: String::new(), pretend, problem: None, memory_only: true, why: None };
        // Left behind if the app was stopped while adding an account, or used without the keyring.
        for left in std::fs::read_dir(vault.folder.join("accounts")).into_iter().flatten().flatten().filter(|f| f.file_name().to_string_lossy().starts_with("new-")) {
            let _ = std::fs::remove_dir_all(left.path());
        }
        let _ = std::fs::remove_dir_all(vault.folder.join(UNSAVED));
        use_secret(&(0..8).flat_map(|_| glib::random_int().to_le_bytes()).collect::<Vec<_>>());
        vault
    }

    /// Takes the keyring's answer. With the secret, everything saved can be read, and keys that were only in memory are saved too.
    pub fn unlock(&mut self, answer: Result<Vec<u8>, glib::Error>) -> bool {
        let secret = match answer {
            Ok(secret) => secret,
            Err(e) => {
                glib::g_warning!("opsdesk-ns", "asking the keyring: {e}");
                self.problem = Some("Ubuntu's keyring didn't open, so your key can't be saved. Try again, or log out of Ubuntu and log in with your password once.".into());
                self.why = Some(e.message().to_string());
                return false;
            }
        };
        use_secret(&secret);
        let (unsaved, last) = (std::mem::take(&mut self.accounts), self.last.clone());
        (self.memory_only, self.problem, self.why) = (false, None, None);
        self.read();
        for account in unsaved {
            // An account that was saved before keeps its name and colour, and gets the key that was used now.
            let before = self.accounts.iter().find(|a| a.id == account.id).cloned();
            let account = before.map_or(account.clone(), |b| Account { name: b.name, colour: b.colour, ..account });
            if let Err(e) = self.save(&account) {
                glib::g_warning!("opsdesk-ns", "saving the key: {e}");
                self.accounts.push(account);
                self.problem = Some("Your key couldn't be saved on this PC.".into());
            }
        }
        if self.accounts.iter().any(|a| a.id == last) {
            self.last = last;
        }
        self.problem.is_none()
    }

    fn file(&self) -> PathBuf {
        self.folder.join("vault.dat")
    }

    fn read(&mut self) {
        let Ok(sealed) = std::fs::read(self.file()) else { return };
        let Some(saved) = protect::open(&sealed).and_then(|b| serde_json::from_slice::<Value>(&b).ok()) else {
            // Only replaced once a new key is added.
            self.problem = Some("Ubuntu couldn't open your saved keys. Paste a key to continue.".into());
            return;
        };
        let text = |v: &Value| v.as_str().unwrap_or_default().to_string();
        self.last = text(&saved["last"]);
        self.accounts = saved["accounts"].as_array().into_iter().flatten().map(|a| Account {
            id: text(&a["id"]), name: text(&a["name"]), email: a["email"].as_str().map(str::to_string), key: text(&a["key"]), colour: a["colour"].as_u64().unwrap_or(0) as usize,
        }).collect();
    }

    fn write(&mut self, accounts: Vec<Account>, last: String) -> std::io::Result<()> {
        if self.memory_only {
            (self.accounts, self.last) = (accounts, last);
            return Ok(());
        }
        let list: Vec<_> = accounts.iter().map(|a| json!({"id": a.id, "name": a.name, "email": a.email, "key": a.key, "colour": a.colour})).collect();
        let sealed = protect::seal(json!({"last": last, "accounts": list}).to_string().as_bytes()).ok_or_else(|| std::io::Error::other(protect::FAILED))?;
        private_folder(&self.folder)?;
        // Written next to it first, so a crash can't leave half a file.
        let new = self.file().with_extension("tmp");
        std::fs::write(&new, sealed)?;
        std::fs::rename(new, self.file())?;
        (self.accounts, self.last, self.problem) = (accounts, last, None);
        Ok(())
    }

    /// The account used most recently, or the first one.
    pub fn last(&self) -> Option<Account> {
        self.accounts.iter().find(|a| a.id == self.last).or(self.accounts.first()).cloned()
    }

    /// Adds an account, or replaces the one with the same id, and remembers it as the last one used.
    pub fn save(&mut self, account: &Account) -> std::io::Result<Account> {
        let mut accounts: Vec<_> = self.accounts.iter().filter(|a| a.id != account.id).cloned().collect();
        let taken = |name: &str| accounts.iter().any(|a| a.name.to_lowercase() == name.to_lowercase());
        let wanted = account.name.trim();
        let name = std::iter::once(wanted.to_string()).chain((2..).map(|n| format!("{wanted} ({n})"))).find(|n| !taken(n)).unwrap_or_default();
        let account = Account { name, ..account.clone() };
        accounts.push(account.clone());
        accounts.sort_by_key(|a| a.name.to_lowercase());
        self.write(accounts, account.id.clone())?;
        Ok(account)
    }

    pub fn remember(&mut self, account: &Account) -> std::io::Result<()> {
        if account.id == self.last { Ok(()) } else { self.write(self.accounts.clone(), account.id.clone()) }
    }

    pub fn remove(&mut self, account: &Account) -> std::io::Result<()> {
        let left = self.accounts.iter().filter(|a| a.id != account.id).cloned().collect();
        self.write(left, self.last.clone())
    }

    pub fn folder_of(&self, id: &str) -> PathBuf {
        // What is kept without the keyring's secret can't be read again, so it stays apart from what can.
        self.folder.join(if self.memory_only { UNSAVED } else { "accounts" }).join(id)
    }

    pub fn sample_folder(&self) -> PathBuf {
        self.folder.join(format!("sample-{}", std::process::id()))
    }

    /// The same Cloudflare account always gets the same id, so adding it again brings its history back.
    pub fn id_for(&self, cloudflare: &[String], key: &str) -> String {
        let mut ids: Vec<_> = cloudflare.iter().filter(|a| !a.is_empty()).map(String::as_str).collect();
        ids.sort_unstable();
        ids.dedup();
        let source = if ids.is_empty() || self.pretend { key.to_string() } else { ids.join(",") };
        glib::compute_checksum_for_string(glib::ChecksumType::Sha256, source).unwrap_or_default().chars().take(32).collect()
    }
}

#[cfg(target_os = "linux")]
fn use_secret(secret: &[u8]) {
    if !protect::unlock(secret) {
        glib::g_warning!("opsdesk-ns", "the keyring's secret can't be used");
    }
}
#[cfg(not(target_os = "linux"))]
fn use_secret(_: &[u8]) {}

/// Only this user may look inside.
fn private_folder(folder: &Path) -> std::io::Result<()> {
    std::fs::create_dir_all(folder)?;
    #[cfg(unix)]
    std::fs::set_permissions(folder, std::os::unix::fs::PermissionsExt::from_mode(0o700))?;
    Ok(())
}
