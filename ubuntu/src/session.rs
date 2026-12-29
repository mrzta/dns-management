//! One connected key (or the sample account) and everything loaded with it.
use crate::vault::Account;
use dnscore::{Client, Error, Kind};
use gtk::{gio, glib};
use serde_json::{Value, json};
use std::cell::{Cell, RefCell};
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::Arc;

/// The rest load slowly, to stay well inside Cloudflare's rate limit.
const LOAD_AT_ONCE: usize = 100;

/// A domain and what is known about it.
pub struct Zone {
    pub id: String,
    pub name: String,
    /// The name as DNS stores it, which differs for names such as zürich.example.
    pub dns_name: String,
    pub data: RefCell<Data>,
}

#[derive(Default, Clone)]
pub struct Data {
    pub info: Value,
    pub records: Vec<Value>,
    pub issues: Vec<Value>,
    /// Changes made outside this app that nobody has confirmed yet.
    pub outside: Vec<Value>,
    pub dnssec: Value,
    pub loaded: bool,
    pub error: Option<String>,
    pub no_copy: bool,
}

impl Zone {
    fn new(info: &Value) -> Rc<Self> {
        let text = |name: &str| info[name].as_str().unwrap_or_default().to_string();
        Rc::new(Self { id: text("id"), name: text("name"), dns_name: text("dns_name"), data: RefCell::new(Data { info: info.clone(), ..Data::default() }) })
    }

    pub fn can_edit(&self) -> bool {
        self.data.borrow().info["can_edit"] == true
    }

    pub fn loaded(&self) -> bool {
        self.data.borrow().loaded
    }

    pub fn account_id(&self) -> String {
        self.data.borrow().info["account"]["id"].as_str().unwrap_or_default().to_string()
    }

    pub fn account_name(&self) -> String {
        self.data.borrow().info["account"]["name"].as_str().map_or_else(|| self.account_id(), str::to_string)
    }

    pub fn warnings(&self) -> usize {
        self.data.borrow().issues.iter().filter(|i| i["level"] == "warning").count()
    }

    pub fn outside_count(&self) -> usize {
        self.data.borrow().outside.iter().map(|o| o["before"]["count"].as_u64().unwrap_or(0) as usize).sum()
    }

    /// Why someone should look at it, or nothing when all is well.
    pub fn attention(&self) -> Vec<String> {
        let mut reasons: Vec<String> = self.data.borrow().error.iter().cloned().collect();
        if self.outside_count() > 0 {
            reasons.push(format!("{} changed outside this app", self.outside_count()));
        }
        if self.warnings() > 0 {
            reasons.push(crate::shown::count(self.warnings(), "health warning"));
        }
        reasons
    }

    fn fill(&self, reply: &Value) {
        let list = |name: &str| reply[name].as_array().cloned().unwrap_or_default();
        *self.data.borrow_mut() = Data {
            info: reply["zone"].clone(), records: list("records"), issues: list("issues"), outside: list("outside"), dnssec: reply["dnssec"].clone(),
            loaded: true, error: None, no_copy: reply["local_copy"] == false,
        };
    }
}

#[derive(Clone, Copy, PartialEq)]
pub enum Mode {
    Live,
    Sample,
    Offline,
}

type OnChange = Box<dyn Fn(&Rc<Zone>)>;

pub struct Session {
    client: Arc<Client>,
    pub mode: Mode,
    /// The saved account this belongs to. None for the sample account.
    pub account: RefCell<Option<Account>>,
    folder: PathBuf,
    pub key: Value,
    pub zones: Vec<Rc<Zone>>,
    pub key_saved: Cell<bool>,
    changed: RefCell<Option<OnChange>>,
}

/// Runs slow work without freezing the window.
async fn away<T: Send + 'static>(work: impl FnOnce() -> Result<T, Error> + Send + 'static) -> Result<T, Error> {
    gio::spawn_blocking(work).await.unwrap_or_else(|_| Err(Error::new(Kind::Api, "Something went wrong in the app.")))
}

impl Session {
    async fn open(mode: Mode, account: Option<Account>, folder: PathBuf, make: impl FnOnce(&Path) -> Result<Client, Error> + Send + 'static) -> Result<Rc<Self>, Error> {
        let place = folder.clone();
        let (client, overview) = away(move || {
            let client = make(&place)?;
            let overview = client.overview()?;
            Ok((client, overview))
        }).await?;
        Ok(Rc::new(Self {
            client: Arc::new(client), mode, account: RefCell::new(account), folder, key: overview["key"].clone(),
            zones: overview["zones"].as_array().into_iter().flatten().map(Zone::new).collect(), key_saved: Cell::new(true), changed: RefCell::default(),
        }))
    }

    /// @param pretend Lets the automated tests add accounts without a real key.
    pub async fn live(account: Account, folder: PathBuf, pretend: bool) -> Result<Rc<Self>, Error> {
        if pretend && account.key.starts_with("sample-") {
            return Self::open(Mode::Live, Some(account), folder, |f| Ok(Client::sample(f))).await;
        }
        let (key, email) = (account.key.clone(), account.email.clone());
        Self::open(Mode::Live, Some(account), folder, move |f| Client::connect(&key, email.as_deref(), f)).await
    }

    /// Shows the copies of this account saved on this PC, view only.
    pub async fn offline(account: Account, folder: PathBuf) -> Result<Rc<Self>, Error> {
        Self::open(Mode::Offline, Some(account), folder, |f| Ok(Client::offline(f))).await
    }

    pub async fn sample(folder: PathBuf) -> Result<Rc<Self>, Error> {
        Self::open(Mode::Sample, None, folder, |f| {
            let _ = std::fs::remove_dir_all(f);
            Ok(Client::sample(f))
        }).await
    }

    pub fn has_copy(folder: &Path) -> bool {
        folder.join("copies").join("overview.dat").exists()
    }

    pub async fn ask<T: Send + 'static>(&self, work: impl FnOnce(&Client) -> Result<T, Error> + Send + 'static) -> Result<T, Error> {
        let client = self.client.clone();
        away(move || work(&client)).await
    }

    pub fn is_sample(&self) -> bool {
        self.mode == Mode::Sample
    }

    /// What the window says is open.
    pub fn label(&self) -> String {
        match self.mode {
            Mode::Sample => "Sample data".into(),
            Mode::Offline => "Offline copy, view only".into(),
            Mode::Live => self.account.borrow().as_ref().map(|a| a.name.clone()).unwrap_or_default(),
        }
    }

    /// What Cloudflare calls the account behind this key.
    pub fn cloudflare_name(&self) -> String {
        let mut names: Vec<_> = self.zones.iter().map(|z| z.account_name()).filter(|n| !n.is_empty()).collect();
        names.dedup();
        match names.len() {
            0 => "Cloudflare account".into(),
            1 => names.swap_remove(0),
            n => format!("{} and {} more", names[0], n - 1),
        }
    }

    /// Told about every domain that finishes loading.
    pub fn on_change(&self, tell: impl Fn(&Rc<Zone>) + 'static) {
        *self.changed.borrow_mut() = Some(Box::new(tell));
    }

    pub async fn load(&self, zone: &Rc<Zone>) {
        let id = zone.id.clone();
        match self.ask(move |c| c.zone(&id)).await {
            Ok(reply) => zone.fill(&reply),
            Err(e) => zone.data.borrow_mut().error = Some(e.message),
        }
        self.tell(zone);
    }

    fn tell(&self, zone: &Rc<Zone>) {
        if let Some(tell) = &*self.changed.borrow() {
            tell(zone);
        }
    }

    /// Looks for changes in the background. Stays silent when there are none, and tries a failure again next time.
    async fn check(&self, zone: &Rc<Zone>) {
        let id = zone.id.clone();
        let Ok(reply) = self.ask(move |c| c.zone(&id)).await else { return };
        let same = {
            let data = zone.data.borrow();
            data.error.is_none() && reply["records"] == json!(data.records) && reply["dnssec"] == data.dnssec && reply["outside"] == json!(data.outside)
        };
        if !same {
            zone.fill(&reply);
            self.tell(zone);
        }
    }

    pub async fn check_all(self: &Rc<Self>) {
        self.each(true, &|| true).await;
    }

    /// Four domains at a time.
    async fn each(self: &Rc<Self>, again: bool, wanted: &dyn Fn() -> bool) {
        let next = Rc::new(Cell::new(0));
        let workers: Vec<_> = (0..4).map(|_| {
            let (me, next) = (self.clone(), next.clone());
            glib::spawn_future_local(async move {
                while let Some(zone) = me.zones.iter().take(LOAD_AT_ONCE).nth(next.replace(next.get() + 1)) {
                    if !zone.loaded() {
                        me.load(zone).await;
                    } else if again {
                        me.check(zone).await;
                    }
                }
            })
        }).collect();
        for worker in workers {
            if !wanted() {
                worker.abort();
            }
            let _ = worker.await;
        }
    }

    /// @param wanted Asked between domains, to stop when this account is no longer shown.
    pub async fn load_all(self: &Rc<Self>, wanted: impl Fn() -> bool) {
        self.each(false, &wanted).await;
        for zone in self.zones.iter().skip(LOAD_AT_ONCE) {
            glib::timeout_future_seconds(1).await;
            if !wanted() {
                return;
            }
            if !zone.loaded() {
                self.load(zone).await;
            }
        }
    }

    /// Deletes this account's copies and history, and nothing of other accounts.
    pub async fn delete_local_data(&self) -> Result<(), Error> {
        let folder = self.folder.clone();
        away(move || {
            let gone = |r: std::io::Result<()>| r.or_else(|e| if e.kind() == std::io::ErrorKind::NotFound { Ok(()) } else { Err(e) });
            gone(std::fs::remove_dir_all(folder.join("copies"))).and_then(|()| gone(std::fs::remove_file(folder.join("history.dat"))))
                .map_err(|e| Error::new(Kind::Api, format!("Couldn't delete everything. {e}")))
        }).await
    }
}

impl Drop for Session {
    /// Nothing of the sample account stays.
    fn drop(&mut self) {
        if self.mode == Mode::Sample {
            let _ = std::fs::remove_dir_all(&self.folder);
        }
    }
}
