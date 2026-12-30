//! The window: the menu on the left, the open page on the right, and which account is open.
use crate::dialogs;
use crate::session::{Session, Zone};
use crate::shown::Row;
use crate::ui::{self, spawn};
use crate::vault::{Account, Vault};
use crate::{accounts, explore, history, overview, start, zone};
use adw::prelude::*;
use dnscore::Error;
use gtk::accessible::Property;
use gtk::{gio, glib};
use std::cell::{Cell, RefCell};
use std::collections::BTreeMap;
use std::rc::Rc;

/// Action, keys and what they do.
pub const SHORTCUTS: [(&str, &str, &str); 6] = [
    ("win.add", "<Control>n", "Add a record"),
    ("win.refresh", "F5", "Refresh"),
    ("win.filter", "<Control>f", "Filter records"),
    ("win.search", "<Control>k", "Search all domains and records"),
    ("win.shortcuts", "<Control>question", "Keyboard shortcuts"),
    ("window.close", "<Control>w", "Close"),
];
const RELEASES: &str = "https://github.com/mrzta/dns-management/releases/latest";
const CHECK_EVERY: u32 = 15 * 60;

/// What is shown on the right.
pub trait Page {
    fn widget(&self) -> adw::NavigationPage;
    /// A domain finished loading or changed.
    fn zone_changed(&self, _: &Rc<Zone>) {}
    /// A keyboard shortcut: add, refresh or filter.
    fn act(&self, _: &str) {}
    /// The domain this page is about.
    fn zone(&self) -> Option<Rc<Zone>> {
        None
    }
}

/// Where an item in the menu leads.
#[derive(Clone)]
enum Target {
    Overview,
    History,
    Explore,
    Accounts,
    Zone(Rc<Zone>),
}

pub struct App {
    pub window: adw::ApplicationWindow,
    toasts: adw::ToastOverlay,
    /// The sign-in page, or everything else.
    whole: gtk::Stack,
    split: adw::NavigationSplitView,
    menu: adw::Sidebar,
    menu_title: adw::WindowTitle,
    /// The menu, or what a search found.
    menu_stack: gtk::Stack,
    search: gtk::SearchEntry,
    found: gtk::ListBox,
    found_targets: RefCell<Vec<(Rc<Zone>, String)>>,
    switcher: gtk::MenuButton,
    targets: RefCell<Vec<(Target, adw::SidebarItem)>>,
    pub vault: RefCell<Vault>,
    session: RefCell<Option<Rc<Session>>>,
    page: RefCell<Option<Rc<dyn Page>>>,
    asking: Cell<bool>,
}

impl App {
    pub fn open(application: &adw::Application, pretend: bool) {
        let application = application.clone();
        let window = adw::ApplicationWindow::builder().application(&application).title("OpsDesk NS").default_width(1180).default_height(780).width_request(360).height_request(400).build();
        window.present();
        spawn(async move {
            let app = Self::build(window, Vault::new(pretend));
            app.actions();
            app.unlock().await;
            app.show_start(start::Request::default());
            let watching = app.clone();
            glib::timeout_add_seconds_local(CHECK_EVERY, move || {
                // Notices changes made elsewhere while the app stays open.
                if let Some(session) = watching.session().filter(|s| s.mode != crate::session::Mode::Offline) {
                    spawn(async move { session.check_all().await });
                }
                glib::ControlFlow::Continue
            });
        });
    }

    fn build(window: adw::ApplicationWindow, vault: Vault) -> Rc<Self> {
        let menu = adw::Sidebar::new();
        let menu_title = adw::WindowTitle::new("OpsDesk NS", &format!("Version {}", crate::VERSION));
        let search = gtk::SearchEntry::builder().placeholder_text("Search all domains and records").margin_start(12).margin_end(12).margin_bottom(6).build();
        search.update_property(&[Property::Label("Search all domains and records")]);
        let found = gtk::ListBox::builder().css_classes(["navigation-sidebar"]).selection_mode(gtk::SelectionMode::None).build();
        let menu_stack = gtk::Stack::new();
        menu_stack.add_named(&menu, Some("menu"));
        menu_stack.add_named(&gtk::ScrolledWindow::builder().hscrollbar_policy(gtk::PolicyType::Never).child(&found).build(), Some("found"));
        let switcher = gtk::MenuButton::builder().margin_start(12).margin_end(12).margin_bottom(6).visible(false).build();

        let more = gio::Menu::new();
        // The Snap Store updates by itself. A snap that was installed from a file has a revision such as x1, and stays as it is.
        if std::env::var("SNAP_REVISION").is_ok_and(|r| r.starts_with('x')) {
            more.append(Some("Look for a newer version"), Some("win.newer"));
        }
        more.append(Some("Keyboard shortcuts"), Some("win.shortcuts"));
        more.append(Some("About OpsDesk NS"), Some("win.about"));
        let header = adw::HeaderBar::builder().title_widget(&menu_title).build();
        header.pack_end(&gtk::MenuButton::builder().icon_name("open-menu-symbolic").tooltip_text("Main menu").menu_model(&more).primary(true).build());
        let side = adw::ToolbarView::new();
        side.add_top_bar(&header);
        side.add_top_bar(&switcher);
        side.add_top_bar(&search);
        side.set_content(Some(&menu_stack));

        let split = adw::NavigationSplitView::builder().sidebar(&adw::NavigationPage::new(&side, "OpsDesk NS")).min_sidebar_width(250.0).max_sidebar_width(320.0).build();
        let whole = gtk::Stack::builder().transition_type(gtk::StackTransitionType::Crossfade).build();
        whole.add_named(&split, Some("app"));
        let toasts = adw::ToastOverlay::new();
        toasts.set_child(Some(&whole));
        window.set_content(Some(&toasts));

        // On a narrow window the menu becomes a page of its own.
        let narrow = adw::Breakpoint::new(adw::BreakpointCondition::new_length(adw::BreakpointConditionLengthType::MaxWidth, 720.0, adw::LengthUnit::Sp));
        narrow.add_setter(&split, "collapsed", Some(&true.to_value()));
        narrow.add_setter(&menu, "mode", Some(&adw::SidebarMode::Page.to_value()));
        window.add_breakpoint(narrow);

        let app = Rc::new(Self {
            window, toasts, whole, split, menu, menu_title, menu_stack, search, found, found_targets: RefCell::default(), switcher, targets: RefCell::default(),
            vault: RefCell::new(vault), session: RefCell::default(), page: RefCell::default(), asking: Cell::new(false),
        });
        app.menu.connect_activated({
            let app = app.clone();
            move |_, at| app.go(at as usize)
        });
        app.search.connect_search_changed({
            let app = app.clone();
            move |_| app.find()
        });
        app.search.connect_activate({
            let app = app.clone();
            move |_| app.open_found(0)
        });
        app.search.connect_stop_search(|s| s.set_text(""));
        app.found.connect_row_activated({
            let app = app.clone();
            move |_, row| app.open_found(row.index() as usize)
        });
        app
    }

    fn actions(self: &Rc<Self>) {
        type Act = Box<dyn Fn(&Rc<App>)>;
        let add = |name: &str, act: Act| {
            let action = gio::SimpleAction::new(name, None);
            let app = self.clone();
            action.connect_activate(move |_, _| act(&app));
            self.window.add_action(&action);
        };
        for name in ["add", "refresh", "filter"] {
            add(name, Box::new(move |app| {
                let page = app.page.borrow().clone();
                if let Some(page) = page { page.act(name) }
            }));
        }
        add("search", Box::new(|app| {
            app.split.set_show_content(false);
            app.search.grab_focus();
        }));
        add("newer", Box::new(|app| app.browse(RELEASES)));
        add("shortcuts", Box::new(|app| {
            let section = adw::ShortcutsSection::new(None);
            for (_, keys, about) in SHORTCUTS {
                section.add(adw::ShortcutsItem::new(about, keys));
            }
            let dialog = adw::ShortcutsDialog::new();
            dialog.add(section);
            dialog.present(Some(&app.window));
        }));
        add("about", Box::new(|app| {
            let about = adw::AboutDialog::builder().application_name("OpsDesk NS").application_icon(crate::ID).version(crate::VERSION).developer_name("OpsDesk")
                .license_type(gtk::License::MitX11).copyright("© 2026 mrzta (OpsDesk)")
                .website("https://opsdesk.tools").issue_url("https://github.com/mrzta/dns-management/issues")
                .comments("Manage your Cloudflare domains safely. This is an independent app. It isn't made or endorsed by Cloudflare. Cloudflare is a trademark of Cloudflare, Inc.").build();
            let why = app.vault.borrow().why.clone().map_or_else(|| "working".to_string(), |why| format!("not working: {why}"));
            about.set_debug_info(&format!("OpsDesk NS {}\nUbuntu's keyring: {why}", crate::VERSION));
            about.present(Some(&app.window));
        }));
    }

    pub fn browse(self: &Rc<Self>, page: &str) {
        let (app, launcher, page) = (self.clone(), gtk::UriLauncher::new(page), page.to_string());
        spawn(async move {
            if launcher.launch_future(Some(&app.window)).await.is_err() {
                dialogs::tell(&app, "Couldn't open your browser", &format!("The address is {page}")).await;
            }
        });
    }

    // ---- Telling and asking --------------------------------------------------------------

    /// A short message, with Undo when there is something to undo.
    pub fn say(&self, message: &str, undo: Option<Box<dyn Fn()>>) {
        let toast = adw::Toast::builder().use_markup(false).title(message).timeout(if undo.is_some() { 12 } else { 5 }).build();
        if let Some(undo) = undo {
            toast.set_button_label(Some("Undo"));
            toast.connect_button_clicked(move |_| undo());
        }
        self.toasts.dismiss_all();
        self.toasts.add_toast(toast);
    }

    pub async fn problem(&self, error: &Error) {
        dialogs::tell(self, "That didn't work", &error.message).await;
    }

    /// Asks only while `page` is still open, so the question is never about another one, and never two at a time.
    pub async fn ask(&self, zone: Option<&Rc<Zone>>, question: dialogs::Question<'_>) -> bool {
        let here = zone.is_none_or(|z| self.page.borrow().as_ref().and_then(|p| p.zone()).is_some_and(|open| Rc::ptr_eq(&open, z)));
        if !here || self.asking.replace(true) {
            return false;
        }
        let yes = dialogs::confirm(self, question).await;
        self.asking.set(false);
        yes
    }

    // ---- The menu ---------------------------------------------------------------------------

    pub fn session(&self) -> Option<Rc<Session>> {
        self.session.borrow().clone()
    }

    fn fill_menu(self: &Rc<Self>, session: &Rc<Session>) {
        self.menu.remove_all();
        let mut targets = Vec::new();
        let first = adw::SidebarSection::new();
        for (title, icon, target) in [
            ("Overview", "go-home-symbolic", Target::Overview), ("History and undo", "document-open-recent-symbolic", Target::History),
            ("All features", "view-list-symbolic", Target::Explore), ("Accounts", "avatar-default-symbolic", Target::Accounts),
        ] {
            let item = adw::SidebarItem::builder().title(title).icon_name(icon).build();
            first.append(item.clone());
            targets.push((target, item));
        }
        self.menu.append(first);
        // One key can reach several Cloudflare accounts, so show which domain belongs to which.
        let mut groups: BTreeMap<String, Vec<Rc<Zone>>> = BTreeMap::new();
        for zone in &session.zones {
            groups.entry(zone.account_name()).or_default().push(zone.clone());
        }
        let several = groups.len() > 1;
        for (name, zones) in groups {
            let section = adw::SidebarSection::new();
            section.set_title(Some(if several { &name } else { "Domains" }));
            for zone in zones {
                let item = adw::SidebarItem::builder().title(&zone.name).icon_name("network-server-symbolic").build();
                section.append(item.clone());
                targets.push((Target::Zone(zone), item));
            }
            self.menu.append(section);
        }
        *self.targets.borrow_mut() = targets;
        for zone in &session.zones {
            self.show_attention(zone);
        }
    }

    fn show_attention(&self, zone: &Rc<Zone>) {
        let targets = self.targets.borrow();
        let Some((_, item)) = targets.iter().find(|(t, _)| matches!(t, Target::Zone(z) if Rc::ptr_eq(z, zone))) else { return };
        let n = zone.warnings() + zone.outside_count();
        let badge = gtk::Label::builder().label(n.to_string()).css_classes(["badge"]).valign(gtk::Align::Center).build();
        badge.update_property(&[Property::Label(&format!("{n} to look at"))]);
        item.set_suffix(if n > 0 { Some(&badge) } else { None });
        item.set_tooltip(zone.data.borrow().error.as_deref());
    }

    fn go(self: &Rc<Self>, at: usize) {
        let Some(target) = self.targets.borrow().get(at).map(|t| t.0.clone()) else { return };
        match target {
            Target::Zone(zone) => self.show(Rc::new(zone::ZonePage::new(self, zone, ""))),
            Target::Overview => self.show(Rc::new(overview::OverviewPage::new(self))),
            Target::History => self.show(Rc::new(history::HistoryPage::new(self))),
            Target::Explore => self.show(Rc::new(explore::ExplorePage::new(self))),
            Target::Accounts => self.show(Rc::new(accounts::AccountsPage::new(self))),
        }
    }

    fn show(&self, page: Rc<dyn Page>) {
        self.split.set_content(Some(&page.widget()));
        self.split.set_show_content(true);
        *self.page.borrow_mut() = Some(page);
    }

    fn select(&self, wanted: impl Fn(&Target) -> bool) {
        if let Some(at) = self.targets.borrow().iter().position(|(t, _)| wanted(t)) {
            self.menu.set_selected(at as u32);
        }
    }

    pub fn open_zone(self: &Rc<Self>, zone: &Rc<Zone>, filter: &str) {
        self.select(|t| matches!(t, Target::Zone(z) if Rc::ptr_eq(z, zone)));
        self.show(Rc::new(zone::ZonePage::new(self, zone.clone(), filter)));
    }

    pub fn open_accounts(self: &Rc<Self>) {
        self.select(|t| matches!(t, Target::Accounts));
        self.show(Rc::new(accounts::AccountsPage::new(self)));
    }

    // ---- Searching -----------------------------------------------------------------------------

    fn find(&self) {
        let typed = self.search.text().trim().to_lowercase();
        self.menu_stack.set_visible_child_name(if typed.is_empty() { "menu" } else { "found" });
        self.found.remove_all();
        self.found_targets.borrow_mut().clear();
        let Some(session) = self.session().filter(|_| !typed.is_empty()) else { return };
        let mut lines: Vec<(String, String, Rc<Zone>, String)> = session.zones.iter().filter(|z| z.name.to_lowercase().contains(&typed)).map(|z| (z.name.clone(), String::new(), z.clone(), String::new())).collect();
        for zone in &session.zones {
            for row in zone.data.borrow().records.iter().map(|r| Row::new(r, zone)).filter(|r| r.full_name.to_lowercase().contains(&typed) || r.value.to_lowercase().contains(&typed)) {
                lines.push((row.about(), row.value.clone(), zone.clone(), row.full_name));
            }
        }
        if lines.is_empty() {
            self.found.append(&gtk::ListBoxRow::builder().activatable(false).child(&ui::label("Nothing found.", &["dim-label"])).build());
        }
        for (title, detail, zone, filter) in lines.into_iter().take(12) {
            let line = gtk::Box::builder().orientation(gtk::Orientation::Vertical).margin_top(6).margin_bottom(6).build();
            line.append(&ui::label(&title, &[]));
            if !detail.is_empty() {
                let detail = ui::label(&detail, &["caption", "dim-label"]);
                detail.set_wrap(false);
                detail.set_ellipsize(gtk::pango::EllipsizeMode::End);
                line.append(&detail);
            }
            self.found.append(&gtk::ListBoxRow::builder().child(&line).build());
            self.found_targets.borrow_mut().push((zone, filter));
        }
    }

    fn open_found(self: &Rc<Self>, at: usize) {
        let Some((zone, filter)) = self.found_targets.borrow().get(at).cloned() else { return };
        self.search.set_text("");
        self.open_zone(&zone, &filter);
    }

    // ---- Accounts ----------------------------------------------------------------------------------

    /// Asks Ubuntu's keyring for this app's secret. The person may have to unlock it first, and can also go on without.
    pub async fn unlock(&self) -> bool {
        let before = self.whole.visible_child();
        let (skip, skipped) = async_channel::bounded::<()>(1);
        let page = start::keyring_page(move || {
            let _ = skip.try_send(());
        });
        self.whole.add_named(&page, Some("keyring"));
        self.whole.set_visible_child(&page);
        let answer = ui::first(crate::keyring::secret(), async move {
            let _ = skipped.recv().await;
            Err(glib::Error::new(gtk::gio::IOErrorEnum::Cancelled, "You chose to go on without it."))
        }).await;
        let kept = self.vault.borrow_mut().unlock(answer);
        if let Some(before) = before {
            self.whole.set_visible_child(&before);
        }
        self.whole.remove(&page);
        kept
    }

    /// Tries the keyring again for the account that is open, and opens it from where it is saved.
    pub async fn save_open_key(self: &Rc<Self>) {
        if !self.unlock().await {
            let why = self.vault.borrow().why.clone().unwrap_or_default();
            return dialogs::tell(self, "Your key still isn't saved", &format!("Ubuntu keeps the secret that protects your key in your \"Login\" keyring, which opens when you log in with your password.\n\nIf your PC logs in by itself, or with a fingerprint, log out of Ubuntu once and log in with your password. Then paste your key here again.\n\nDetails: {why}")).await;
        }
        let account = self.session().and_then(|s| s.account.borrow().clone());
        let Some(account) = account.and_then(|a| self.vault.borrow().accounts.iter().find(|s| s.id == a.id).cloned()) else { return };
        match self.open_account(account, None).await {
            Ok(()) => self.say("Your key is saved", None),
            Err(e) => self.problem(&e).await,
        }
    }

    pub fn show_start(self: &Rc<Self>, request: start::Request) {
        let page = start::StartPage::open(self, request);
        if let Some(old) = self.whole.child_by_name("start") {
            self.whole.remove(&old);
        }
        self.whole.add_named(&page, Some("start"));
        self.whole.set_visible_child_name("start");
    }

    /// Goes back to the account that is still open.
    pub fn cancel_start(&self) {
        self.whole.set_visible_child_name("app");
    }

    /// Opens a saved account. The one that was open stays open if this fails.
    pub async fn open_account(self: &Rc<Self>, account: Account, zone: Option<String>) -> Result<(), Error> {
        let (folder, pretend) = (self.vault.borrow().folder_of(&account.id), self.vault.borrow().pretend);
        let session = Session::live(account, folder, pretend).await?;
        self.use_session(session, zone);
        Ok(())
    }

    pub async fn open_offline(self: &Rc<Self>, account: Account) -> Result<(), Error> {
        let folder = self.vault.borrow().folder_of(&account.id);
        let session = Session::offline(account, folder).await?;
        self.use_session(session, None);
        Ok(())
    }

    pub async fn open_sample(self: &Rc<Self>) -> Result<(), Error> {
        let folder = self.vault.borrow().sample_folder();
        let session = Session::sample(folder).await?;
        self.use_session(session, None);
        Ok(())
    }

    /// Checks a new key, saves it and opens it. A key that is already saved is just opened.
    pub async fn add_account(self: &Rc<Self>, key: String, email: Option<String>) -> Result<(), Error> {
        let known = self.vault.borrow().accounts.iter().find(|a| a.key == key).cloned();
        if let Some(known) = known {
            return self.open_account(known, None).await;
        }
        // Which folder it gets depends on whose account it is, so look first.
        let pretend = self.vault.borrow().pretend;
        let staging = self.vault.borrow().folder_of(&format!("new-{}", glib::uuid_string_random()));
        let draft = Account { id: String::new(), name: String::new(), email, key, colour: 0 };
        let first = Session::live(draft.clone(), staging.clone(), pretend).await;
        let looked = first.map(|s| (s.zones.iter().map(|z| z.account_id()).collect::<Vec<_>>(), s.cloudflare_name()));
        let _ = std::fs::remove_dir_all(&staging);
        let (owners, name) = looked?;
        let id = self.vault.borrow().id_for(&owners, &draft.key);
        // A new key for an account that is already here replaces the old key, and keeps the name and colour.
        let known = self.vault.borrow().accounts.iter().find(|a| a.id == id).cloned();
        let (name, colour) = known.map_or_else(|| (name, ui::first_colour(&id)), |k| (k.name, k.colour));
        let mut account = Account { id, name, colour, ..draft };
        let saved = self.vault.borrow_mut().save(&account);
        let mut kept = !self.vault.borrow().memory_only;
        match saved {
            Ok(saved) => account = saved,
            Err(e) => {
                glib::g_warning!("opsdesk-ns", "saving the key: {e}");
                kept = false;
            }
        }
        let folder = self.vault.borrow().folder_of(&account.id);
        let session = Session::live(account, folder, pretend).await?;
        session.key_saved.set(kept);
        self.use_session(session, None);
        Ok(())
    }

    fn use_session(self: &Rc<Self>, session: Rc<Session>, zone: Option<String>) {
        *self.session.borrow_mut() = Some(session.clone());
        session.on_change({
            let (app, id) = (self.clone(), Rc::as_ptr(&session));
            move |zone| {
                if app.session().is_none_or(|s| Rc::as_ptr(&s) != id) {
                    return;
                }
                app.show_attention(zone);
                let page = app.page.borrow().clone();
                if let Some(page) = page { page.zone_changed(zone) }
            }
        });
        self.search.set_text("");
        self.fill_menu(&session);
        self.show_accounts();
        let open = session.zones.iter().find(|z| Some(&z.name) == zone.as_ref()).or(session.zones.first()).cloned();
        match open {
            Some(zone) => self.open_zone(&zone, ""),
            None => self.open_accounts(),
        }
        self.whole.set_visible_child_name("app");
        if let Some(account) = session.account.borrow().as_ref().filter(|_| session.key_saved.get())
            && let Err(e) = self.vault.borrow_mut().remember(account) {
            glib::g_warning!("opsdesk-ns", "remembering the account: {e}"); // only a convenience
        }
        let app = self.clone();
        spawn(async move {
            let id = Rc::as_ptr(&session);
            session.load_all(|| app.session().is_some_and(|s| Rc::as_ptr(&s) == id)).await;
        });
    }

    /// The name and colour of the open account, and the way to the others.
    pub fn show_accounts(self: &Rc<Self>) {
        let Some(session) = self.session() else { return };
        self.menu_title.set_subtitle(&format!("Version {}", crate::VERSION));
        let account = session.account.borrow().clone();
        let face = gtk::Box::builder().spacing(10).build();
        if let Some(account) = &account {
            face.append(&ui::dot(account.colour));
        }
        let name = gtk::Label::builder().label(session.label()).xalign(0.0).hexpand(true).ellipsize(gtk::pango::EllipsizeMode::End).build();
        face.append(&name);
        face.append(&gtk::Image::from_icon_name("pan-down-symbolic"));
        self.switcher.set_child(Some(&face));
        self.switcher.set_visible(true);
        self.switcher.update_property(&[Property::Label(&format!("Account: {}", session.label()))]);

        let list = gtk::ListBox::builder().css_classes(["navigation-sidebar"]).selection_mode(gtk::SelectionMode::None).build();
        let popover = gtk::Popover::builder().child(&list).build();
        let others: Vec<_> = self.vault.borrow().accounts.iter().filter(|a| account.as_ref().is_none_or(|open| open.id != a.id)).cloned().collect();
        for other in &others {
            let line = gtk::Box::builder().spacing(10).build();
            line.append(&ui::dot(other.colour));
            line.append(&ui::label(&other.name, &[]));
            list.append(&line);
        }
        list.append(&ui::label("Add another account...", &[]));
        list.connect_row_activated({
            let (app, popover) = (self.clone(), popover.clone());
            move |_, row| {
                popover.popdown();
                app.show_start(match others.get(row.index() as usize) {
                    Some(other) => start::Request { account: Some(other.clone()), ..Default::default() },
                    None => start::Request { adding: true, ..Default::default() },
                });
            }
        });
        self.switcher.set_popover(Some(&popover));
    }

    /// Closes the account and starts again.
    pub fn leave(self: &Rc<Self>) {
        *self.page.borrow_mut() = None;
        *self.session.borrow_mut() = None;
        self.show_start(start::Request::default());
    }

    /// A thin line in the account's colour, for the top of every page.
    pub fn stripe(&self) -> gtk::Box {
        let colour = self.session().and_then(|s| s.account.borrow().as_ref().map(|a| a.colour));
        let line = gtk::Box::builder().css_classes(["stripe"]).visible(colour.is_some()).build();
        if let Some(colour) = colour {
            line.add_css_class(&format!("account-{colour}"));
        }
        line
    }

    /// A page with a header bar and the account's colour below it.
    pub fn frame(&self, title: &str, header: &adw::HeaderBar, content: &impl IsA<gtk::Widget>) -> adw::NavigationPage {
        let view = adw::ToolbarView::new();
        view.add_top_bar(header);
        view.add_top_bar(&self.stripe());
        view.set_content(Some(content));
        adw::NavigationPage::new(&view, title)
    }
}
