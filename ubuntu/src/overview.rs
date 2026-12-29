//! Every account at a glance: what needs attention, and what changed recently.
use crate::app::{App, Page};
use crate::session::{Mode, Session, Zone};
use crate::shown::{count, history_title, short_time};
use crate::start::Request;
use crate::ui::{self, spawn};
use crate::vault::Account;
use adw::prelude::*;
use gtk::glib;
use std::cell::{Cell, RefCell};
use std::rc::Rc;

const RECENT: usize = 12;

/// What is known about an account, live or from the copy on this PC. No session until it was checked once.
struct View {
    account: Option<Account>,
    session: Option<Rc<Session>>,
    state: String,
}

pub struct OverviewPage {
    app: Rc<App>,
    session: Rc<Session>,
    page: adw::NavigationPage,
    title: adw::WindowTitle,
    check: gtk::Button,
    sheet: ui::Sheet,
    views: RefCell<Vec<View>>,
    recent: RefCell<Option<Vec<(String, String)>>>,
    busy: Cell<bool>,
}

impl OverviewPage {
    pub fn new(app: &Rc<App>) -> Rc<Self> {
        let session = app.session().expect("an open account");
        let title = adw::WindowTitle::new("Overview", "");
        let header = adw::HeaderBar::builder().title_widget(&title).build();
        let sheet = ui::Sheet::new();
        let page = app.frame("Overview", &header, &sheet.widget);
        let check = ui::icon_button("view-refresh-symbolic", "Check all accounts now");
        header.pack_start(&check);
        let me = Rc::new(Self { app: app.clone(), session, page, title, check, sheet, views: RefCell::default(), recent: RefCell::default(), busy: Cell::new(false) });
        me.check.connect_clicked({
            let me = me.clone();
            move |_| me.look(true)
        });
        me.look(false);
        me
    }

    /// @param live Asks Cloudflare about every account, instead of using the copies on this PC.
    fn look(self: &Rc<Self>, live: bool) {
        if self.busy.replace(true) {
            return;
        }
        self.check.set_sensitive(false);
        let me = self.clone();
        spawn(async move {
            let open = me.session.account.borrow().clone();
            let others: Vec<_> = if me.session.is_sample() { Vec::new() } else { me.app.vault.borrow().accounts.iter().filter(|a| open.as_ref().is_none_or(|o| o.id != a.id)).cloned().collect() };
            let mut views = vec![View { account: open, session: Some(me.session.clone()), state: if me.session.mode == Mode::Offline { "Copy on this PC" } else { "Open now" }.into() }];
            views.extend(others.iter().map(|a| View { account: Some(a.clone()), session: None, state: if live { "Checking..." } else { "Not checked yet" }.into() }));
            *me.views.borrow_mut() = views;
            me.show();
            if live && me.session.mode != Mode::Offline {
                me.session.check_all().await;
            }
            let pretend = me.app.vault.borrow().pretend;
            for (at, account) in others.into_iter().enumerate() {
                let folder = me.app.vault.borrow().folder_of(&account.id);
                if !live && !Session::has_copy(&folder) {
                    continue;
                }
                let looked = if live { Session::live(account.clone(), folder, pretend).await } else { Session::offline(account.clone(), folder).await };
                let view = match looked {
                    Ok(session) => {
                        session.load_all(|| true).await;
                        let now = glib::DateTime::now_local().and_then(|n| n.format("%H:%M")).unwrap_or_default();
                        View { account: Some(account), session: Some(session), state: if live { format!("Checked at {now}") } else { "From the last copy on this PC".into() } }
                    }
                    Err(e) => View { account: Some(account), session: None, state: e.message },
                };
                me.views.borrow_mut()[at + 1] = view;
                me.show();
            }
            me.load_recent().await;
            me.busy.set(false);
            me.check.set_sensitive(true);
            me.show();
        });
    }

    async fn load_recent(&self) {
        let sessions: Vec<_> = self.views.borrow().iter().filter_map(|v| v.session.clone().map(|s| (s, v.account.as_ref().map(|a| a.name.clone()).unwrap_or_default()))).collect();
        let several = self.views.borrow().len() > 1;
        let mut all = Vec::new();
        for (session, name) in sessions {
            for entry in session.ask(|c| Ok(c.history())).await.unwrap_or_default().into_iter().take(RECENT) {
                let when = short_time(&entry["time"]);
                all.push((entry["time"].as_u64().unwrap_or(0), history_title(&entry), if several { format!("{when}, {name}") } else { when }));
            }
        }
        all.sort_by_key(|e| std::cmp::Reverse(e.0));
        *self.recent.borrow_mut() = Some(all.into_iter().take(RECENT).map(|(_, title, when)| (title, when)).collect());
    }

    fn show(self: &Rc<Self>) {
        let views = self.views.borrow();
        let zones: Vec<Rc<Zone>> = views.iter().filter_map(|v| v.session.as_ref()).flat_map(|s| s.zones.iter().cloned()).collect();
        let attention = zones.iter().filter(|z| !z.attention().is_empty()).count();
        self.title.set_subtitle(&format!("{} in {}, {}", count(zones.len(), "domain"), count(views.len(), "account"), if attention == 0 { "nothing needs attention".into() } else { format!("{attention} to look at") }));
        let mut groups: Vec<gtk::Widget> = views.iter().map(|v| self.account(v).upcast()).collect();
        if let Some(recent) = &*self.recent.borrow() {
            let rows: Vec<_> = if recent.is_empty() { vec![ui::row("No changes yet", "")] } else { recent.iter().map(|(title, when)| ui::row(title, when)).collect() };
            groups.push(ui::group("Recent changes", "", rows).upcast());
        }
        self.sheet.show(groups);
    }

    fn account(self: &Rc<Self>, view: &View) -> adw::PreferencesGroup {
        let name = view.account.as_ref().map_or("Sample data", |a| a.name.as_str());
        let group = ui::group(name, &view.state, [] as [gtk::Widget; 0]);
        let side = gtk::Box::builder().spacing(12).build();
        if let Some(account) = &view.account {
            side.append(&ui::dot(account.colour));
        }
        let is_open = view.session.as_ref().is_some_and(|s| Rc::ptr_eq(s, &self.session));
        if !is_open {
            let (app, account) = (self.app.clone(), view.account.clone());
            side.append(&ui::button("Switch to", Some(name), move || app.show_start(Request { account: account.clone(), ..Default::default() })));
        }
        group.set_header_suffix(Some(&side));
        let Some(session) = &view.session else { return group };
        let attention: Vec<_> = session.zones.iter().filter(|z| !z.attention().is_empty()).cloned().collect();
        if session.zones.iter().any(|z| !z.loaded() && z.data.borrow().error.is_none()) {
            group.add(&ui::row("Loading domains...", ""));
        } else if attention.is_empty() {
            let all = count(session.zones.len(), "domain");
            group.add(&ui::icon_row("emblem-ok-symbolic", &if session.zones.is_empty() { "No domains".into() } else { format!("All {all} look good") }, ""));
        }
        for zone in attention {
            let (app, account, reasons) = (self.app.clone(), view.account.clone(), zone.attention().join(", "));
            group.add(&ui::link_row(&zone.name.clone(), &reasons, move || {
                if is_open { app.open_zone(&zone, "") } else { app.show_start(Request { account: account.clone(), zone: Some(zone.name.clone()), ..Default::default() }) }
            }));
        }
        group
    }
}

impl Page for Rc<OverviewPage> {
    fn widget(&self) -> adw::NavigationPage {
        self.page.clone()
    }

    fn zone_changed(&self, _: &Rc<Zone>) {
        self.show();
    }

    fn act(&self, what: &str) {
        if what == "refresh" {
            self.look(true);
        }
    }
}
