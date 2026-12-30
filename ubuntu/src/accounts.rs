//! The saved accounts, the open key, and what is kept on this PC.
use crate::app::{App, Page};
use crate::dialogs::{self, Question};
use crate::session::{Mode, Session};
use crate::shown::{count, text};
use crate::start::Request;
use crate::ui::{self, spawn};
use crate::vault::Account;
use adw::prelude::*;
use dnscore::{Error, Kind};
use gtk::glib;
use std::rc::Rc;

const LICENCES: &str = include_str!("../licences.txt");

pub struct AccountsPage {
    app: Rc<App>,
    session: Rc<Session>,
    page: adw::NavigationPage,
    sheet: ui::Sheet,
}

impl AccountsPage {
    pub fn new(app: &Rc<App>) -> Rc<Self> {
        let sheet = ui::Sheet::new();
        let page = app.frame("Accounts", &adw::HeaderBar::new(), &sheet.widget);
        let me = Rc::new(Self { app: app.clone(), session: app.session().expect("an open account"), page, sheet });
        me.show();
        me
    }

    fn show(self: &Rc<Self>) {
        let mut groups: Vec<gtk::Widget> = Vec::new();
        if self.session.zones.is_empty() {
            groups.push(ui::group("", "", [ui::icon_row("dialog-information-symbolic", "Your key works, but it can't see any domains",
                "If you haven't added a domain to Cloudflare yet, do that first. If you have, edit the key on Cloudflare and include your domains under Zone Resources.")]).upcast());
        }
        if !self.session.is_sample() {
            let list = ui::group("Accounts", "Each account keeps its own domains, history and copies.", self.app.vault.borrow().accounts.iter().map(|a| self.account(a)));
            let app = self.app.clone();
            list.set_header_suffix(Some(&ui::button("Add account", None, move || app.show_start(Request { adding: true, ..Default::default() }))));
            groups.push(list.upcast());
        }
        groups.push(self.open_now().upcast());
        let about = ui::group("", "This app is independent and isn't made or endorsed by Cloudflare. Cloudflare is a trademark of Cloudflare, Inc. The app sends your key only to Cloudflare and collects no data.", [{
            let app = self.app.clone();
            ui::link_row("Licences", "The open source software in this app", move || show_licences(&app))
        }]);
        groups.push(about.upcast());
        self.sheet.show(groups);
    }

    fn open_now(self: &Rc<Self>) -> adw::PreferencesGroup {
        let session = &self.session;
        let (title, detail) = match session.mode {
            Mode::Sample => ("Sample data", "Nothing here is real, and changes disappear when you close the app.".into()),
            Mode::Offline => ("Offline copy", "You're looking at the copy saved on this PC. Reopen the app when you're online to make changes.".into()),
            Mode::Live if session.key["type"] == "global" => ("Global API Key", "This key can do anything in your Cloudflare account. An API token limited to your domains is safer.".into()),
            Mode::Live => ("API token", expiry(text(&session.key, "expires_on"))),
        };
        let mut rows = vec![
            ui::icon_row("dialog-password-symbolic", title, &detail),
            ui::icon_row("network-server-symbolic", &count(session.zones.len(), "domain"), &format!("{} you can edit", session.zones.iter().filter(|z| z.can_edit()).count())),
        ];
        if !session.is_sample() && !session.key_saved.get() {
            let unsaved = ui::icon_row("dialog-warning-symbolic", "Your key isn't saved", "Ubuntu's keyring didn't open, so you'd need to paste it again next time. Once it's saved, your history starts from that moment.");
            let app = self.app.clone();
            unsaved.add_suffix(&ui::button("Save it", Some("Your key"), move || {
                let app = app.clone();
                spawn(async move { app.save_open_key().await });
            }));
            rows.push(unsaved);
        }
        if session.is_sample() {
            let leave = ui::icon_row("system-log-out-symbolic", "Leave sample data", "Go back and connect your own account.");
            let app = self.app.clone();
            leave.add_suffix(&ui::button("Leave", None, move || app.leave()));
            rows.push(leave);
        } else {
            let local = ui::icon_row("folder-symbolic", "Local copies and history", "Kept only on this PC, for this account, so you can undo and restore.");
            let me = self.clone();
            local.add_suffix(&ui::button("Delete", Some("Local copies and history"), move || me.delete_local_data()));
            rows.push(local);
        }
        ui::group(&session.label(), "", rows)
    }

    fn account(self: &Rc<Self>, account: &Account) -> adw::ActionRow {
        let open = self.session.account.borrow().as_ref().is_some_and(|a| a.id == account.id);
        let row = ui::row(&account.name, if open { "Open now" } else { "Saved on this PC" });
        row.add_prefix(&ui::dot(account.colour));
        if !open {
            let (app, account) = (self.app.clone(), account.clone());
            row.add_suffix(&ui::button("Switch to", Some(&account.name.clone()), move || app.show_start(Request { account: Some(account.clone()), ..Default::default() })));
        }
        for (name, act) in [("Rename", Self::rename as fn(&Rc<Self>, Account)), ("Remove", Self::remove)] {
            let (me, account) = (self.clone(), account.clone());
            row.add_suffix(&ui::button(name, Some(&account.name.clone()), move || act(&me, account.clone())));
        }
        row
    }

    fn rename(self: &Rc<Self>, account: Account) {
        let me = self.clone();
        spawn(async move {
            let Some((name, colour)) = dialogs::name_and_colour(&me.app, &account.name, account.colour).await else { return };
            let saved = me.app.vault.borrow_mut().save(&Account { name, colour, ..account.clone() });
            match saved {
                Ok(renamed) => {
                    let open = me.session.account.borrow().as_ref().is_some_and(|a| a.id == renamed.id);
                    if open {
                        *me.session.account.borrow_mut() = Some(renamed);
                    }
                    me.app.show_accounts();
                    me.app.open_accounts(); // the colour also shows at the top of the page
                }
                Err(e) => me.failed("saving", &e).await,
            }
        });
    }

    async fn failed(&self, doing: &str, e: &std::io::Error) {
        self.app.problem(&Error::new(Kind::Api, format!("Something went wrong while {doing}. ({e})"))).await;
    }

    fn remove(self: &Rc<Self>, account: Account) {
        let me = self.clone();
        spawn(async move {
            let message = "Your domains stay exactly as they are, and the key keeps working until you delete it on Cloudflare. The change history stays on this PC, and comes back if you add the account again.";
            if !me.app.ask(None, Question { title: &format!("Remove {}?", account.name), message, yes: "Remove", danger: true, acknowledge: None }).await {
                return;
            }
            let removed = me.app.vault.borrow_mut().remove(&account);
            if let Err(e) = removed {
                return me.failed("removing it", &e).await;
            }
            if me.session.account.borrow().as_ref().is_some_and(|a| a.id == account.id) {
                me.app.leave();
            } else {
                me.app.show_accounts();
                me.show();
            }
        });
    }

    fn delete_local_data(self: &Rc<Self>) {
        let me = self.clone();
        spawn(async move {
            let message = "You won't be able to undo earlier changes or restore older records. This can't be reversed. Your live domains aren't affected.";
            if !me.app.ask(None, Question { title: "Delete local copies and history?", message, yes: "Delete", danger: true, acknowledge: None }).await {
                return;
            }
            match me.session.delete_local_data().await {
                Ok(()) => me.app.say("Local copies and history deleted.", None),
                Err(e) => me.app.problem(&e).await,
            }
        });
    }
}

fn expiry(date: &str) -> String {
    glib::DateTime::from_iso8601(date, None).and_then(|d| d.to_local()).and_then(|d| d.format("%-d %B %Y"))
        .map_or_else(|_| "Doesn't expire. You can set an end date on Cloudflare for extra safety.".into(), |d| format!("Expires {d}"))
}

fn show_licences(app: &Rc<App>) {
    let (text, _) = ui::code(LICENCES, "Licences", false);
    text.set_max_content_height(-1);
    text.set_vexpand(true);
    text.remove_css_class("card");
    let view = adw::ToolbarView::new();
    view.add_top_bar(&adw::HeaderBar::new());
    view.set_content(Some(&text));
    adw::Dialog::builder().title("Licences").content_width(760).content_height(640).child(&view).build().present(Some(&app.window));
}

impl Page for Rc<AccountsPage> {
    fn widget(&self) -> adw::NavigationPage {
        self.page.clone()
    }
}
