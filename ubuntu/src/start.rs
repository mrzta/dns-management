//! Asks for a key, or opens a saved account.
use crate::app::App;
use crate::session::Session;
use crate::shown::needs_email;
use crate::ui::{self, spawn};
use crate::vault::Account;
use adw::prelude::*;
use dnscore::{Error, Kind};
use gtk::glib;
use std::rc::Rc;

const KEYS: &str = "https://dash.cloudflare.com/profile/api-tokens";

#[derive(Default)]
pub struct Request {
    /// Open this account instead of the last one used.
    pub account: Option<Account>,
    pub adding: bool,
    /// The domain to show once the account is open.
    pub zone: Option<String>,
}

/// Shown while Ubuntu's keyring is asked for this app's secret. Usually it answers before anything can be read.
pub fn keyring_page(skip: impl Fn() + 'static) -> gtk::Widget {
    let page = adw::StatusPage::builder().icon_name("dialog-password-symbolic").title("Opening your saved keys...").visible(false).build();
    let help = gtk::Box::builder().orientation(gtk::Orientation::Vertical).spacing(18).visible(false).build();
    let text = ui::label("Ubuntu may be asking for your password, to unlock your keyring. That is where the secret that protects your Cloudflare key is kept.", &[]);
    text.set_justify(gtk::Justification::Center);
    text.set_xalign(0.5);
    let without = ui::button("Continue without saving", None, skip);
    without.set_halign(gtk::Align::Center);
    without.add_css_class("pill");
    help.append(&text);
    help.append(&without);
    page.set_child(Some(&help));
    for (after, widget) in [(700, page.upcast_ref::<gtk::Widget>()), (4000, help.upcast_ref())] {
        let widget = widget.downgrade();
        glib::timeout_add_local_once(std::time::Duration::from_millis(after), move || {
            if let Some(widget) = widget.upgrade() {
                widget.set_visible(true);
            }
        });
    }
    let view = adw::ToolbarView::new();
    view.add_top_bar(&adw::HeaderBar::builder().title_widget(&adw::WindowTitle::new("OpsDesk NS", &format!("Version {}", crate::VERSION))).build());
    view.set_content(Some(&page));
    view.upcast()
}

pub struct StartPage {
    app: Rc<App>,
    stack: gtk::Stack,
    problem: adw::Banner,
    key: adw::PasswordEntryRow,
    email: adw::EntryRow,
    connect: gtk::Button,
    saved: adw::PreferencesGroup,
    zone: Option<String>,
}

impl StartPage {
    pub fn open(app: &Rc<App>, request: Request) -> gtk::Widget {
        let key = adw::PasswordEntryRow::builder().title("Cloudflare key (API token)").build();
        let email = adw::EntryRow::builder().title("Cloudflare login email").input_purpose(gtk::InputPurpose::Email).visible(false).build();
        let connect = gtk::Button::builder().label("Connect").css_classes(["suggested-action", "pill"]).halign(gtk::Align::Center).sensitive(false).build();
        let saved = adw::PreferencesGroup::builder().visible(false).build();
        let me = Rc::new(Self { app: app.clone(), stack: gtk::Stack::new(), problem: adw::Banner::builder().use_markup(false).build(), key, email, connect, saved, zone: request.zone });

        let form = ui::Sheet::new();
        let title = adw::StatusPage::builder().icon_name(crate::ID).title(if request.adding { "Add another account" } else { "Connect to Cloudflare" })
            .description("Paste your key once. Your domains and everything your key can reach will load by themselves.").css_classes(["compact"]).build();
        let entry = ui::group("", "", [me.key.upcast_ref::<gtk::Widget>(), me.email.upcast_ref()].map(Clone::clone));
        let help = ui::row("Don't have a key?", "On Cloudflare, choose Create Token, pick the \"Edit zone DNS\" template, select your domains, and copy the key it shows you.");
        help.add_suffix(&ui::button("Create a key", None, {
            let app = app.clone();
            move || app.browse(KEYS)
        }));
        let small = ui::label(
            "Your key is encrypted on this PC with a secret from Ubuntu's keyring, and sent only to Cloudflare.\n\nThis is an independent app. It isn't made or endorsed by Cloudflare. Cloudflare is a trademark of Cloudflare, Inc.",
            &["caption", "dim-label"],
        );
        let sample = gtk::Button::builder().label("Just looking? Try with sample data").css_classes(["flat"]).halign(gtk::Align::Center).visible(!request.adding).build();
        sample.connect_clicked({
            let me = me.clone();
            move |_| me.run(None, |app| async move { app.open_sample().await })
        });
        form.show([title.upcast(), entry.upcast(), me.connect.clone().upcast(), me.saved.clone().upcast(), ui::group("", "", [help]).upcast(), small.upcast(), sample.upcast()]);

        let header = adw::HeaderBar::builder().title_widget(&adw::WindowTitle::new("OpsDesk NS", &format!("Version {}", crate::VERSION))).build();
        if app.session().is_some() {
            header.pack_start(&ui::button("Cancel", None, {
                let app = app.clone();
                move || app.cancel_start()
            }));
        }
        let view = adw::ToolbarView::new();
        view.add_top_bar(&header);
        view.add_top_bar(&me.problem);
        view.set_content(Some(&form.widget));
        me.stack.add_named(&view, Some("form"));
        let wait = gtk::Box::builder().orientation(gtk::Orientation::Vertical).spacing(18).valign(gtk::Align::Center).build();
        wait.append(&adw::Spinner::builder().width_request(48).height_request(48).build());
        wait.append(&gtk::Label::new(Some("Loading your domains...")));
        me.stack.add_named(&wait, Some("wait"));

        me.key.connect_changed({
            let me = me.clone();
            move |row| {
                let typed = row.text();
                me.connect.set_sensitive(!typed.trim().is_empty());
                me.email.set_visible(needs_email(typed.trim()));
            }
        });
        for row in [me.key.upcast_ref::<adw::EntryRow>(), &me.email] {
            let me = me.clone();
            row.connect_entry_activated(move |_| me.connect());
        }
        me.connect.connect_clicked({
            let me = me.clone();
            move |_| me.connect()
        });
        me.problem.connect_button_clicked({
            let me = me.clone();
            move |_| {
                let app = me.app.clone();
                spawn(async move {
                    app.unlock().await;
                    app.show_start(Request::default());
                });
            }
        });
        me.begin(request.account, request.adding);
        me.stack.clone().upcast()
    }

    fn begin(self: &Rc<Self>, wanted: Option<Account>, adding: bool) {
        if let Some(problem) = &self.app.vault.borrow().problem {
            self.warn(problem);
            self.problem.set_button_label(self.app.vault.borrow().memory_only.then_some("Try again"));
        }
        if adding {
            return;
        }
        let account = wanted.or_else(|| self.app.vault.borrow().last());
        if let Some(account) = account {
            self.connect_saved(account);
        }
    }

    fn warn(&self, message: &str) {
        self.problem.set_title(message);
        self.problem.set_button_label(None);
        self.problem.set_revealed(true);
    }

    fn connect(self: &Rc<Self>) {
        let key = self.key.text().trim().to_string();
        if key.is_empty() {
            return;
        }
        let email = needs_email(&key).then(|| self.email.text().trim().to_string());
        self.run(None, |app| async move { app.add_account(key, email).await });
    }

    fn connect_saved(self: &Rc<Self>, account: Account) {
        let zone = self.zone.clone();
        self.run(Some(account.clone()), |app| async move { app.open_account(account, zone).await });
    }

    /// Shows the spinner while `work` opens an account, and what to do when it can't.
    fn run<F: Future<Output = Result<(), Error>>>(self: &Rc<Self>, saved: Option<Account>, work: impl FnOnce(Rc<App>) -> F + 'static) {
        let me = self.clone();
        self.stack.set_visible_child_name("wait");
        self.problem.set_revealed(false);
        spawn(async move {
            let result = work(me.app.clone()).await;
            me.stack.set_visible_child_name("form");
            let Err(e) = result else { return };
            me.warn(&saved.as_ref().map_or_else(|| e.message.clone(), |a| format!("{}: {}", a.name, e.message)));
            me.show_saved(saved, &e);
        });
    }

    /// The ways back in after a saved account didn't open.
    fn show_saved(self: &Rc<Self>, failed: Option<Account>, error: &Error) {
        let old = self.saved.clone();
        let fresh = adw::PreferencesGroup::new();
        let mut any = false;
        let mut add = |text: String, click: Box<dyn Fn()>| {
            fresh.add(&ui::link_row(&text, "", click));
            any = true;
        };
        if let Some(account) = failed.clone() {
            if error.kind != Kind::Auth {
                let (me, account) = (self.clone(), account.clone());
                add("Try again with my saved key".into(), Box::new(move || me.connect_saved(account.clone())));
            }
            if error.kind == Kind::Network && Session::has_copy(&self.app.vault.borrow().folder_of(&account.id)) {
                let me = self.clone();
                add("Open the copy on this PC (view only)".into(), Box::new(move || {
                    let open = account.clone();
                    me.run(Some(open.clone()), |app| async move { app.open_offline(open).await });
                }));
            }
        }
        for other in self.app.vault.borrow().accounts.iter().filter(|a| failed.as_ref().is_none_or(|f| f.id != a.id)).cloned() {
            let me = self.clone();
            add(format!("Open {}", other.name), Box::new(move || me.connect_saved(other.clone())));
        }
        // The group keeps its place in the page.
        while let Some(row) = old.row(0) {
            old.remove(&row);
        }
        while let Some(row) = fresh.row(0) {
            fresh.remove(&row);
            old.add(&row);
        }
        old.set_visible(any);
    }
}
