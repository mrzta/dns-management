//! One domain: its records, health, features and copies, and everything that can be done with them.
use crate::app::{App, Page};
use crate::dialogs::{self, Outside, Question};
use crate::session::{Session, Zone};
use crate::shown::{Row, can_proxy, count, describe, diff_lines, long_time, short_time, text, ttl_text, words};
use crate::ui::{self, spawn};
use adw::prelude::*;
use dnscore::Error;
use gtk::accessible::Property;
use gtk::{gio, glib};
use serde_json::{Value, json};
use std::cell::{Cell, RefCell};
use std::collections::BTreeSet;
use std::rc::Rc;

const TTLS: [(&str, u64); 4] = [("Automatic", 1), ("5 minutes", 300), ("1 hour", 3600), ("1 day", 86400)];

pub struct ZonePage {
    app: Rc<App>,
    session: Rc<Session>,
    zone: Rc<Zone>,
    page: adw::NavigationPage,
    title: adw::WindowTitle,
    busy: adw::Spinner,
    working: Cell<u32>,
    outside: adw::Banner,
    problem: adw::Banner,
    stack: adw::ViewStack,
    add: gtk::Button,
    export: gtk::Button,
    select: gtk::ToggleButton,
    email: gtk::Button,
    // Records
    filter: gtk::SearchEntry,
    kinds: gtk::DropDown,
    rows: gio::ListStore,
    none: gtk::Label,
    ticks: gtk::ColumnViewColumn,
    ticked: RefCell<BTreeSet<String>>,
    bar: gtk::Revealer,
    chosen: gtk::Label,
    need_any: RefCell<Vec<gtk::Widget>>,
    need_proxy: RefCell<Vec<gtk::Widget>>,
    // The other tabs
    health: ui::Sheet,
    features: ui::Sheet,
    features_loaded: Cell<bool>,
    copies: ui::Sheet,
}

fn row_of(item: &gtk::ListItem) -> Option<Row> {
    item.item().and_downcast::<glib::BoxedAnyObject>().map(|o| o.borrow::<Row>().clone())
}

/// A column that shows text.
fn column(title: &str, class: Option<&'static str>, read: impl Fn(&Row) -> String + 'static) -> gtk::ColumnViewColumn {
    let factory = gtk::SignalListItemFactory::new();
    factory.connect_setup(move |_, item| {
        let label = gtk::Label::builder().xalign(0.0).ellipsize(gtk::pango::EllipsizeMode::End).build();
        if let Some(class) = class {
            label.add_css_class(class);
        }
        item.downcast_ref::<gtk::ListItem>().expect("a list item").set_child(Some(&label));
    });
    factory.connect_bind(move |_, item| {
        let item = item.downcast_ref::<gtk::ListItem>().expect("a list item");
        if let (Some(row), Some(label)) = (row_of(item), item.child().and_downcast::<gtk::Label>()) {
            let text = read(&row);
            label.set_tooltip_text(Some(&text));
            label.set_label(&text);
        }
    });
    gtk::ColumnViewColumn::builder().title(title).factory(&factory).resizable(true).build()
}

impl ZonePage {
    pub fn new(app: &Rc<App>, zone: Rc<Zone>, filter: &str) -> Rc<Self> {
        let session = app.session().expect("an open account");
        let title = adw::WindowTitle::new(&zone.name, "");
        let header = adw::HeaderBar::builder().title_widget(&title).build();
        let add = ui::icon_button("list-add-symbolic", "Add record");
        let refresh = ui::icon_button("view-refresh-symbolic", "Refresh");
        let export = ui::icon_button("document-save-symbolic", "Export records");
        let busy = adw::Spinner::builder().visible(false).build();
        for widget in [add.upcast_ref::<gtk::Widget>(), refresh.upcast_ref(), export.upcast_ref()] {
            header.pack_start(widget);
        }
        header.pack_end(&busy);

        let filter_box = gtk::SearchEntry::builder().placeholder_text("Filter by name, value or note").text(filter).hexpand(true).max_width_chars(40).build();
        filter_box.update_property(&[Property::Label("Filter records")]);
        let kinds = gtk::DropDown::from_strings(&["All types"]);
        kinds.update_property(&[Property::Label("Record type")]);
        let select = gtk::ToggleButton::builder().label("Select").tooltip_text("Change several records at once").build();
        let email = gtk::Button::builder().label("Set up email").tooltip_text("Google Workspace or Microsoft 365").build();
        let ticks = gtk::ColumnViewColumn::builder().visible(false).build();
        let stack = adw::ViewStack::new();
        let chosen = gtk::Label::builder().label("0 selected").css_classes(["heading"]).margin_start(6).margin_end(6).accessible_role(gtk::AccessibleRole::Status).build();
        let none = ui::label("", &["dim-label"]);
        none.set_halign(gtk::Align::Center);
        none.set_margin_top(48);

        let content = gtk::Box::builder().orientation(gtk::Orientation::Vertical).build();
        let page = app.frame(&zone.name, &header, &content);
        let me = Rc::new(Self {
            app: app.clone(), session, page, title, busy, working: Cell::new(0), stack, add, export, select, email, filter: filter_box, kinds,
            outside: adw::Banner::builder().use_markup(false).button_label("See changes").build(), problem: adw::Banner::builder().use_markup(false).build(),
            rows: gio::ListStore::new::<glib::BoxedAnyObject>(), none, ticks, ticked: RefCell::default(), bar: gtk::Revealer::builder().transition_type(gtk::RevealerTransitionType::SlideUp).build(), chosen,
            need_any: RefCell::default(), need_proxy: RefCell::default(), health: ui::Sheet::new(), features: ui::Sheet::new(), features_loaded: Cell::new(false), copies: ui::Sheet::new(), zone,
        });

        let records = me.records();
        for (name, title, icon, widget) in [
            ("records", "Records", "view-list-symbolic", records.upcast_ref::<gtk::Widget>()), ("health", "Health", "emblem-ok-symbolic", me.health.widget.upcast_ref()),
            ("features", "Features", "applications-system-symbolic", me.features.widget.upcast_ref()), ("restore", "Restore", "document-open-recent-symbolic", me.copies.widget.upcast_ref()),
        ] {
            me.stack.add_titled_with_icon(widget, Some(name), title, icon);
        }
        let tabs = adw::InlineViewSwitcher::builder().stack(&me.stack).halign(gtk::Align::Center).margin_top(6).margin_bottom(6).build();
        content.append(&me.outside);
        content.append(&me.problem);
        content.append(&tabs);
        content.append(&me.stack);
        me.stack.set_vexpand(true);

        let on = |button: &gtk::Button, act: fn(&Rc<Self>)| {
            let me = me.clone();
            button.connect_clicked(move |_| act(&me));
        };
        on(&me.add, |me| me.edit(None, Value::Null));
        on(&refresh, |me| me.refresh());
        on(&me.export, |me| me.save_copy());
        on(&me.email, |me| me.set_up_email());
        me.outside.connect_button_clicked({
            let me = me.clone();
            move |_| me.show_outside()
        });
        me.filter.connect_search_changed({
            let me = me.clone();
            move |_| me.show_rows()
        });
        me.stack.connect_visible_child_name_notify({
            let me = me.clone();
            move |stack| match stack.visible_child_name().as_deref() {
                Some("features") if !me.features_loaded.get() => me.load_features(),
                Some("restore") => me.load_copies(),
                _ => {}
            }
        });
        me.show();
        if !me.zone.loaded() {
            me.start(|me| async move { me.reload().await; Ok(()) });
        }
        me
    }

    // ---- Working --------------------------------------------------------------------------

    /// Runs work with a spinner and shows any problem.
    fn start<F: Future<Output = Result<(), Error>>>(self: &Rc<Self>, work: impl FnOnce(Rc<Self>) -> F + 'static) {
        let me = self.clone();
        spawn(async move {
            me.working.set(me.working.get() + 1);
            me.busy.set_visible(true);
            let result = work(me.clone()).await;
            me.working.set(me.working.get() - 1);
            me.busy.set_visible(me.working.get() > 0);
            if let Err(e) = result {
                me.app.problem(&e).await;
            }
        });
    }

    async fn reload(&self) {
        self.session.load(&self.zone).await;
    }

    fn undo(self: &Rc<Self>, id: &str, target: &Rc<Zone>) -> Option<Box<dyn Fn()>> {
        let (me, id, target) = (self.clone(), id.to_string(), target.clone());
        Some(Box::new(move || {
            let (id, target) = (id.clone(), target.clone());
            me.start(|me| async move {
                me.session.ask(move |c| c.undo(&id)).await?;
                me.app.say("Undone.", None);
                me.session.load(&target).await;
                Ok(())
            });
        }))
    }

    fn refresh(self: &Rc<Self>) {
        self.features_loaded.set(false);
        self.start(|me| async move { me.reload().await; Ok(()) });
        match self.stack.visible_child_name().as_deref() {
            Some("features") => self.load_features(),
            Some("restore") => self.load_copies(),
            _ => {}
        }
    }

    // ---- Showing ----------------------------------------------------------------------------

    fn show(self: &Rc<Self>) {
        let data = self.zone.data.borrow().clone();
        let status = if data.info["status"] == "active" { "Active" } else { "Not active yet" };
        self.title.set_subtitle(&if data.loaded { format!("{status}, {}{}", count(data.records.len(), "record"), if self.zone.can_edit() { "" } else { ", view only" }) } else if data.error.is_some() { String::new() } else { "Loading...".into() });
        let can_edit = data.loaded && self.zone.can_edit();
        for widget in [self.add.upcast_ref::<gtk::Widget>(), self.select.upcast_ref(), self.email.upcast_ref()] {
            widget.set_sensitive(can_edit);
        }
        self.export.set_sensitive(data.loaded);
        let problem = data.error.clone().or_else(|| data.no_copy.then(|| "Couldn't save a copy of this domain on this PC, so Restore won't include how it is now. Check your free space.".into()));
        self.problem.set_title(problem.as_deref().unwrap_or_default());
        self.problem.set_revealed(problem.is_some());

        let outside = self.zone.outside_count();
        let since = data.outside.iter().filter_map(|o| o["before"]["since"].as_u64()).min().unwrap_or(0);
        self.outside.set_title(&if outside > 0 { format!("{} changed outside this app since {}. If that wasn't you or your team, check them now.", count(outside, "record"), short_time(&json!(since))) } else { String::new() });
        self.outside.set_revealed(outside > 0);
        if let Some(child) = self.stack.child_by_name("health") {
            let n = self.zone.warnings();
            self.stack.page(&child).set_title(Some(&if n > 0 { format!("Health ({n})") } else { "Health".into() }));
        }

        let before = self.kind();
        let mut kinds: Vec<String> = data.records.iter().map(|r| text(r, "type").to_string()).collect();
        kinds.sort();
        kinds.dedup();
        kinds.insert(0, "All types".into());
        let names: Vec<_> = kinds.iter().map(String::as_str).collect();
        self.kinds.set_model(Some(&gtk::StringList::new(&names)));
        self.kinds.set_selected(before.and_then(|b| kinds.iter().position(|k| *k == b)).unwrap_or(0) as u32);
        self.show_rows();
        self.show_health();
    }

    /// The type to show, if not all.
    fn kind(&self) -> Option<String> {
        self.kinds.selected_item().and_downcast::<gtk::StringObject>().filter(|_| self.kinds.selected() > 0).map(|s| s.string().into())
    }

    fn all_rows(&self) -> Vec<Row> {
        self.zone.data.borrow().records.iter().map(|r| Row::new(r, &self.zone)).collect()
    }

    fn matching(&self) -> Vec<Row> {
        let (words, kind) = (self.filter.text(), self.kind());
        self.all_rows().into_iter().filter(|r| kind.as_ref().is_none_or(|k| *k == r.kind) && r.has(&words)).collect()
    }

    fn show_rows(&self) {
        let rows = self.matching();
        let items: Vec<_> = rows.into_iter().map(glib::BoxedAnyObject::new).collect();
        self.none.set_visible(self.zone.loaded() && items.is_empty());
        self.none.set_label(if self.zone.data.borrow().records.is_empty() { "No records yet. Choose Add record to create the first one." } else { "Nothing matches your filter." });
        self.rows.splice(0, self.rows.n_items(), &items);
        self.show_chosen();
    }

    // ---- Records --------------------------------------------------------------------------------

    fn records(self: &Rc<Self>) -> adw::BreakpointBin {
        let tools = gtk::Box::builder().spacing(8).margin_top(6).margin_bottom(6).margin_start(12).margin_end(12).build();
        let pair = |a: &gtk::Widget, b: &gtk::Widget| {
            let line = gtk::Box::builder().spacing(8).build();
            line.append(a);
            line.append(b);
            tools.append(&line);
            line
        };
        pair(self.filter.upcast_ref(), self.kinds.upcast_ref()).set_hexpand(true);
        pair(self.select.upcast_ref(), self.email.upcast_ref());
        self.kinds.connect_selected_notify({
            let me = self.clone();
            move |_| me.show_rows()
        });

        let table = gtk::ColumnView::builder().model(&gtk::NoSelection::new(Some(self.rows.clone()))).single_click_activate(true).css_classes(["records"]).build();
        table.update_property(&[Property::Label("Records")]);
        self.ticks.set_factory(Some(&self.tick_factory()));
        let name = column("Name", None, |r| r.name.clone());
        let value = column("Value", None, |r| r.value.clone());
        let proxy = column("Proxy", Some("dim-label"), |r| r.proxy.into());
        let ttl = column("TTL", Some("dim-label"), |r| r.ttl.clone());
        name.set_expand(true);
        value.set_expand(true);
        for column in [&self.ticks, &column("Type", Some("heading"), |r| r.kind.clone()), &name, &value, &proxy, &ttl, &self.buttons()] {
            table.append_column(column);
        }
        table.connect_activate({
            let me = self.clone();
            move |_, at| {
                let Some(row) = me.rows.item(at).and_downcast::<glib::BoxedAnyObject>().map(|o| o.borrow::<Row>().clone()) else { return };
                if me.select.is_active() { me.tick(&row.id, !me.ticked.borrow().contains(&row.id)) } else { me.edit(Some(row), Value::Null) }
            }
        });

        // A narrow window has no room for everything.
        let bin = adw::BreakpointBin::builder().width_request(300).height_request(200).vexpand(true).build();
        let whole = gtk::Box::builder().orientation(gtk::Orientation::Vertical).build();
        let narrow = adw::Breakpoint::new(adw::BreakpointCondition::new_length(adw::BreakpointConditionLengthType::MaxWidth, 620.0, adw::LengthUnit::Sp));
        for column in [&proxy, &ttl] {
            narrow.add_setter(column, "visible", Some(&false.to_value()));
        }
        narrow.add_setter(&tools, "orientation", Some(&gtk::Orientation::Vertical.to_value()));
        bin.add_breakpoint(narrow);
        let over = gtk::Overlay::builder().vexpand(true).child(&gtk::ScrolledWindow::builder().child(&table).build()).build();
        self.none.set_valign(gtk::Align::Start);
        over.add_overlay(&self.none);
        whole.append(&tools);
        whole.append(&over);
        whole.append(&self.bar);
        bin.set_child(Some(&whole));

        self.fill_bar();
        self.select.connect_toggled({
            let me = self.clone();
            move |button| {
                let on = button.is_active();
                button.set_label(if on { "Done" } else { "Select" });
                me.ticks.set_visible(on);
                me.bar.set_reveal_child(on);
                me.ticked.borrow_mut().clear();
                me.show_rows();
            }
        });
        bin
    }

    fn tick_factory(self: &Rc<Self>) -> gtk::SignalListItemFactory {
        let factory = gtk::SignalListItemFactory::new();
        factory.connect_setup({
            let me = self.clone();
            move |_, item| {
                let item = item.downcast_ref::<gtk::ListItem>().expect("a list item");
                let check = gtk::CheckButton::new();
                let (me, weak) = (me.clone(), item.downgrade());
                check.connect_toggled(move |check| {
                    if let Some(row) = weak.upgrade().as_ref().and_then(row_of) {
                        me.tick(&row.id, check.is_active());
                    }
                });
                item.set_child(Some(&check));
            }
        });
        factory.connect_bind({
            let me = self.clone();
            move |_, item| {
                let item = item.downcast_ref::<gtk::ListItem>().expect("a list item");
                if let (Some(row), Some(check)) = (row_of(item), item.child().and_downcast::<gtk::CheckButton>()) {
                    check.update_property(&[Property::Label(&format!("Select {}", row.about()))]);
                    let on = me.ticked.borrow().contains(&row.id);
                    check.set_active(on);
                }
            }
        });
        factory
    }

    fn buttons(self: &Rc<Self>) -> gtk::ColumnViewColumn {
        let factory = gtk::SignalListItemFactory::new();
        factory.connect_setup({
            let me = self.clone();
            move |_, item| {
                let item = item.downcast_ref::<gtk::ListItem>().expect("a list item");
                let line = gtk::Box::builder().spacing(2).build();
                for (icon, delete) in [("document-edit-symbolic", false), ("user-trash-symbolic", true)] {
                    let button = gtk::Button::builder().icon_name(icon).css_classes(["flat"]).valign(gtk::Align::Center).build();
                    let (me, weak) = (me.clone(), item.downgrade());
                    button.connect_clicked(move |_| {
                        let Some(row) = weak.upgrade().as_ref().and_then(row_of) else { return };
                        if delete { me.delete(row) } else { me.edit(Some(row), Value::Null) }
                    });
                    line.append(&button);
                }
                item.set_child(Some(&line));
            }
        });
        factory.connect_bind({
            let me = self.clone();
            move |_, item| {
                let item = item.downcast_ref::<gtk::ListItem>().expect("a list item");
                let (Some(row), Some(line)) = (row_of(item), item.child()) else { return };
                line.set_sensitive(me.zone.can_edit() && !me.select.is_active());
                for (button, what) in [(line.first_child(), "Edit"), (line.last_child(), "Delete")] {
                    if let Some(button) = button {
                        button.set_tooltip_text(Some(what));
                        button.update_property(&[Property::Label(&format!("{what} {}", row.about()))]);
                    }
                }
            }
        });
        gtk::ColumnViewColumn::builder().factory(&factory).build()
    }

    /// @param template What to fill in for a new record.
    fn edit(self: &Rc<Self>, row: Option<Row>, template: Value) {
        if !self.zone.can_edit() || !self.zone.loaded() {
            return;
        }
        self.start(|me| async move {
            let is_new = row.is_none();
            let Some(id) = dialogs::record(&me.app, me.session.clone(), me.zone.clone(), row.map_or(template, |r| r.json), is_new).await else { return Ok(()) };
            me.app.say(if is_new { "Record added." } else { "Record saved." }, me.undo(&id, &me.zone));
            me.reload().await;
            Ok(())
        });
    }

    fn delete(self: &Rc<Self>, row: Row) {
        self.start(|me| async move {
            let message = format!("{}\n{}\n\nAnything using it will stop working. You can undo this from History.", row.about(), row.value);
            if !me.app.ask(Some(&me.zone), Question { title: "Delete this record?", message: &message, yes: "Delete", danger: true, acknowledge: None }).await {
                return Ok(());
            }
            let (zone, id, seen) = (me.zone.id.clone(), row.id.clone(), row.json["modified_on"].as_str().map(str::to_string));
            let reply = me.session.ask(move |c| c.delete_record(&zone, &id, seen.as_deref())).await?;
            me.app.say(&format!("Deleted {}.", row.about()), me.undo(text(&reply, "history_id"), &me.zone));
            me.reload().await;
            Ok(())
        });
    }

    // ---- Several records ------------------------------------------------------------------------------

    fn fill_bar(self: &Rc<Self>) {
        let line = adw::WrapBox::builder().child_spacing(8).line_spacing(8).align(0.0).margin_top(8).margin_bottom(8).margin_start(12).margin_end(12).build();
        line.append(&self.chosen);
        let add = |label: &str, about: Option<&str>, act: fn(&Rc<Self>)| {
            let me = self.clone();
            let button = ui::button(label, about, move || act(&me));
            line.append(&button);
            button.upcast::<gtk::Widget>()
        };
        add("Select all", None, |me| {
            let all = me.matching().into_iter().map(|r| r.id);
            me.ticked.borrow_mut().extend(all);
            me.show_rows();
        });
        let delete = add("Delete", Some("selected records"), |me| {
            let ids: Vec<_> = me.chosen_rows().into_iter().map(|r| r.id).collect();
            me.change(format!("Delete {}", count(ids.len(), "record")), json!({"delete": ids}), true);
        });
        let on = add("Proxy on", None, |me| me.change_chosen("Turn the proxy on", &json!({"proxied": true})));
        let off = add("Proxy off", None, |me| me.change_chosen("Turn the proxy off", &json!({"proxied": false})));
        let list = gtk::Box::builder().orientation(gtk::Orientation::Vertical).build();
        let popover = gtk::Popover::builder().child(&list).build();
        for (name, seconds) in TTLS {
            let (me, popover) = (self.clone(), popover.clone());
            let choice = ui::button(name, None, move || {
                popover.popdown();
                me.change_chosen(&format!("Set TTL to {}", ttl_text(seconds)), &json!({"ttl": seconds}));
            });
            choice.add_css_class("flat");
            list.append(&choice);
        }
        let ttl = gtk::MenuButton::builder().label("TTL").popover(&popover).direction(gtk::ArrowType::Up).build();
        line.append(&ttl);
        let copy = add("Copy to...", None, |me| me.copy_chosen());
        let below = gtk::Box::builder().orientation(gtk::Orientation::Vertical).build();
        below.append(&gtk::Separator::new(gtk::Orientation::Horizontal));
        below.append(&line);
        self.bar.set_child(Some(&below));
        *self.need_any.borrow_mut() = vec![delete, ttl.upcast(), copy];
        *self.need_proxy.borrow_mut() = vec![on, off];
    }

    fn tick(&self, id: &str, on: bool) {
        let changed = if on { self.ticked.borrow_mut().insert(id.into()) } else { self.ticked.borrow_mut().remove(id) };
        if !changed {
            return;
        }
        // Draws the row again when it was chosen by clicking somewhere else on it.
        for at in 0..self.rows.n_items() {
            if let Some(item) = self.rows.item(at).and_downcast::<glib::BoxedAnyObject>().filter(|o| o.borrow::<Row>().id == id) {
                let again = glib::BoxedAnyObject::new(item.borrow::<Row>().clone());
                let rows = self.rows.clone();
                glib::idle_add_local_once(move || if rows.item(at).as_ref() == Some(item.upcast_ref::<glib::Object>()) { rows.splice(at, 1, &[again]) });
            }
        }
        self.show_chosen();
    }

    /// What is ticked and still there.
    fn chosen_rows(&self) -> Vec<Row> {
        let ticked = self.ticked.borrow();
        self.all_rows().into_iter().filter(|r| ticked.contains(&r.id)).collect()
    }

    fn show_chosen(&self) {
        let rows = self.chosen_rows();
        self.chosen.set_label(&format!("{} selected", rows.len()));
        for widget in self.need_any.borrow().iter() {
            widget.set_sensitive(!rows.is_empty());
        }
        for widget in self.need_proxy.borrow().iter() {
            widget.set_sensitive(!rows.is_empty() && rows.iter().all(|r| can_proxy(&r.kind)));
        }
    }

    fn change_chosen(self: &Rc<Self>, title: &str, changes: &Value) {
        let list: Vec<_> = self.chosen_rows().iter().map(|r| json!({"id": r.id, "changes": changes})).collect();
        self.change(title.into(), json!({"change": list}), false);
    }

    fn change(self: &Rc<Self>, title: String, request: Value, danger: bool) {
        self.start(move |me| async move { let zone = me.zone.clone(); me.review(zone, title, request, Vec::new(), danger).await });
    }

    /// Shows exactly what will change, makes the changes together, and offers to undo them together.
    async fn review(self: Rc<Self>, target: Rc<Zone>, title: String, request: Value, notes: Vec<String>, danger: bool) -> Result<(), Error> {
        let (id, wanted) = (target.id.clone(), request.clone());
        let diff = self.session.ask(move |c| c.preview_batch(&id, &wanted)).await?;
        let lines = diff_lines(&diff, &target, ["Add", "Change", "Delete"]);
        let skipped = dialogs::skipped_lines(&diff, &target).join("\n");
        if lines.is_empty() {
            let message = if skipped.is_empty() { "Everything is already set up that way.".into() } else { format!("Left out:\n{skipped}") };
            dialogs::tell(&self.app, "There's nothing to change", &message).await;
            return Ok(());
        }
        let mut all: Vec<String> = notes.iter().map(|n| format!("Note: {n}")).collect();
        all.extend(lines.iter().cloned());
        if !skipped.is_empty() {
            all.push(format!("Left out:\n{skipped}"));
        }
        let changes = count(lines.len(), "change");
        let question = Question { title: &format!("{title} on {}?", target.name), message: &all.join("\n\n"), yes: &format!("Make {changes}"), danger, acknowledge: None };
        if !self.app.ask(Some(&self.zone), question).await {
            return Ok(());
        }
        let (id, fingerprint) = (target.id.clone(), text(&diff, "fingerprint").to_string());
        let reply = self.session.ask(move |c| c.apply_batch(&id, &title, &request, &fingerprint)).await?;
        self.select.set_active(false);
        self.session.load(&target).await;
        self.app.say(&format!("{changes} made on {}.", target.name), self.undo(text(&reply, "history_id"), &target));
        Ok(())
    }

    fn copy_chosen(self: &Rc<Self>) {
        self.start(|me| async move {
            let ids: Vec<_> = me.chosen_rows().into_iter().map(|r| r.id).collect();
            let targets: Vec<_> = me.session.zones.iter().filter(|z| !Rc::ptr_eq(z, &me.zone) && z.can_edit()).cloned().collect();
            if targets.is_empty() {
                dialogs::tell(&me.app, "Nowhere to copy to", "There's no other domain in this account that you can edit.").await;
                return Ok(());
            }
            let Some((at, rewrite)) = dialogs::copy(&me.app, ids.len(), &me.zone.name, targets.iter().map(|z| z.name.clone()).collect()).await else { return Ok(()) };
            let (from, to, title) = (me.zone.id.clone(), targets[at].id.clone(), format!("Copy {} from {}", count(ids.len(), "record"), me.zone.name));
            let request = me.session.ask(move |c| c.copy_records(&from, &json!(ids), &to, rewrite)).await?;
            me.review(targets[at].clone(), title, request, Vec::new(), false).await
        });
    }

    fn set_up_email(self: &Rc<Self>) {
        self.start(|me| async move {
            let Some(setup) = dialogs::email(&me.app, me.session.clone(), me.zone.clone()).await else { return Ok(()) };
            let notes = setup["notes"].as_array().into_iter().flatten().filter_map(|n| n.as_str().map(str::to_string)).collect();
            let zone = me.zone.clone();
            me.review(zone, text(&setup, "title").into(), setup["request"].clone(), notes, false).await
        });
    }

    fn show_outside(self: &Rc<Self>) {
        self.start(|me| async move {
            let lines: Vec<_> = me.zone.data.borrow().outside.iter().flat_map(|o| diff_lines(&o["before"], &me.zone, ["Added", "Changed", "Deleted"])).collect();
            match dialogs::outside(&me.app, &me.zone.name, &lines.join("\n\n")).await {
                Outside::Fine => {
                    let id = me.zone.id.clone();
                    me.session.ask(move |c| { c.mark_seen(&id); Ok(()) }).await?;
                    me.reload().await;
                }
                Outside::Restore => me.stack.set_visible_child_name("restore"),
                Outside::Later => {}
            }
            Ok(())
        });
    }

    /// Saves all records to a file the person chooses.
    fn save_copy(self: &Rc<Self>) {
        self.start(|me| async move {
            let id = me.zone.id.clone();
            let records = me.session.ask(move |c| c.export(&id)).await?;
            let today = glib::DateTime::now_local().and_then(|n| n.format("%Y-%m-%d")).unwrap_or_default();
            let dialog = gtk::FileDialog::builder().title("Export records").initial_name(format!("{} {today}.txt", me.zone.name)).build();
            let Ok(file) = dialog.save_future(Some(&me.app.window)).await else { return Ok(()) }; // cancelled
            match file.replace_contents_future(records.into_bytes(), None, false, gio::FileCreateFlags::PRIVATE).await {
                Ok(_) => me.app.say("Records saved.", None),
                Err((_, e)) => dialogs::tell(&me.app, "Couldn't save the file", e.message()).await,
            }
            Ok(())
        });
    }

    // ---- Health -----------------------------------------------------------------------------------------

    fn show_health(self: &Rc<Self>) {
        let data = self.zone.data.borrow().clone();
        if !data.loaded {
            return;
        }
        let mut rows: Vec<adw::ActionRow> = Vec::new();
        if data.issues.is_empty() {
            rows.push(ui::icon_row("emblem-ok-symbolic", "Everything looks good", "No problems found with this domain."));
        }
        for issue in &data.issues {
            let title = text(issue, "title");
            let row = ui::icon_row(if issue["level"] == "warning" { "dialog-warning-symbolic" } else { "dialog-information-symbolic" }, title, text(issue, "detail"));
            if !issue["fix"].is_null() && self.zone.can_edit() {
                let (me, fix) = (self.clone(), issue["fix"].clone());
                let button = ui::button("Review fix", Some(title), move || me.edit(None, fix.clone()));
                button.add_css_class("suggested-action");
                row.add_suffix(&button);
            }
            rows.push(row);
        }
        let mut more = Vec::new();
        if !data.dnssec.is_null() {
            let on = matches!(data.dnssec["status"].as_str(), Some("active" | "pending"));
            let detail = if on { format!("On. Add this DS record where you bought the domain, if you haven't yet:\n{}", text(&data.dnssec, "ds")) } else { "Off. Turning it on stops attackers from forging DNS answers for this domain.".into() };
            let row = ui::icon_row("security-high-symbolic", "DNSSEC", &detail);
            if self.zone.can_edit() {
                let me = self.clone();
                row.add_suffix(&ui::button(if on { "Turn off" } else { "Turn on" }, Some("DNSSEC"), move || me.set_dnssec(!on)));
            }
            more.push(row);
        }
        let servers: Vec<_> = data.info["name_servers"].as_array().into_iter().flatten().filter_map(Value::as_str).collect();
        more.push(ui::icon_row("network-server-symbolic", "Nameservers", &servers.join(", ")));
        self.health.show([ui::group("", "", rows).upcast(), ui::group("", "", more).upcast()]);
    }

    fn set_dnssec(self: &Rc<Self>, on: bool) {
        self.start(move |me| async move {
            let word = if on { "on" } else { "off" };
            let message = if on { "Cloudflare will create a DS record. DNSSEC starts protecting the domain once you add that record where you bought the domain." }
                else { "First remove the DS record where you bought the domain, and wait a day. If you turn DNSSEC off while that record still exists, your website and email will stop working for many people." };
            let question = Question { title: &format!("Turn {word} DNSSEC for {}?", me.zone.name), message, yes: if on { "Turn on" } else { "I removed it, turn off" }, danger: !on, acknowledge: None };
            if !me.app.ask(Some(&me.zone), question).await {
                return Ok(());
            }
            let id = me.zone.id.clone();
            me.session.ask(move |c| c.set_dnssec(&id, on)).await?;
            me.reload().await;
            me.app.say(&format!("DNSSEC is {word}."), None);
            Ok(())
        });
    }

    // ---- Features -------------------------------------------------------------------------------------------

    fn load_features(self: &Rc<Self>) {
        self.features_loaded.set(true);
        self.features.wait();
        self.start(|me| async move {
            let id = me.zone.id.clone();
            let features = match me.session.ask(move |c| c.features(&id)).await {
                Ok(features) => features,
                Err(e) => {
                    me.features_loaded.set(false);
                    me.features.show([]);
                    return Err(e);
                }
            };
            let of = |state: &str| features.as_array().into_iter().flatten().filter(|f| f["state"] == state).cloned().collect::<Vec<_>>();
            let ready = ui::group("Ready to use", "", [ui::icon_row("view-list-symbolic", "DNS records", if me.zone.can_edit() { "View and edit" } else { "View only" })]);
            for feature in of("available") {
                ready.add(&me.feature(&feature));
            }
            for feature in of("error") {
                ready.add(&ui::icon_row("dialog-error-symbolic", text(&feature, "title"), text(&feature, "data")));
            }
            let mut groups = vec![ready.upcast()];
            let locked = of("locked");
            if !locked.is_empty() {
                let group = ui::group("Locked", "Your key doesn't include these. To unlock one, edit your key on Cloudflare and add the permission shown, then refresh.",
                    locked.iter().map(|f| ui::icon_row("changes-prevent-symbolic", text(f, "title"), &format!("Needs the \"{}\" permission", text(f, "permission")))));
                let app = me.app.clone();
                group.set_header_suffix(Some(&ui::button("Edit my key", None, move || app.browse("https://dash.cloudflare.com/profile/api-tokens"))));
                groups.push(group.upcast());
            }
            me.features.show(groups);
            Ok(())
        });
    }

    fn feature(self: &Rc<Self>, feature: &Value) -> adw::ExpanderRow {
        let row = adw::ExpanderRow::builder().use_markup(false).title(text(feature, "title")).build();
        if feature["id"] != "settings" {
            let words = ui::label(&describe(&feature["data"]), &[]);
            for set in [gtk::Label::set_margin_top, gtk::Label::set_margin_bottom, gtk::Label::set_margin_start, gtk::Label::set_margin_end] {
                set(&words, 12);
            }
            words.set_selectable(true);
            row.add_row(&words);
            return row;
        }
        let cache = ui::row("Cache", "Cloudflare keeps copies of your site's files");
        let me = self.clone();
        cache.add_suffix(&ui::button("Clear cache", None, move || me.clear_cache()));
        row.add_row(&cache);
        for setting in feature["data"].as_array().into_iter().flatten() {
            row.add_row(&self.setting(setting));
        }
        row
    }

    fn setting(self: &Rc<Self>, setting: &Value) -> gtk::Widget {
        let (id, value) = (text(setting, "id").to_string(), &setting["value"]);
        let name = words(&id);
        if !matches!(value.as_str(), Some("on" | "off")) || setting["editable"] == false {
            return ui::row(&name, &describe(value)).upcast();
        }
        let row = adw::SwitchRow::builder().use_markup(false).title(&name).active(value == "on").build();
        let (me, going_back) = (self.clone(), Rc::new(Cell::new(false)));
        row.connect_active_notify(move |row| {
            if going_back.get() {
                return;
            }
            let (row, on, id, name, going_back) = (row.clone(), row.is_active(), id.clone(), name.clone(), going_back.clone());
            row.set_sensitive(false);
            me.start(move |me| async move {
                let zone = me.zone.id.clone();
                let result = me.session.ask(move |c| c.set_setting(&zone, &id, &json!(if on { "on" } else { "off" }))).await;
                match &result {
                    Ok(_) => me.app.say(&format!("{name} is {}. You can undo this from History.", if on { "on" } else { "off" }), None),
                    Err(_) => {
                        going_back.set(true);
                        row.set_active(!on);
                        going_back.set(false);
                    }
                }
                row.set_sensitive(true);
                result.map(drop)
            });
        });
        row.upcast()
    }

    fn clear_cache(self: &Rc<Self>) {
        self.start(|me| async move {
            let message = "Cloudflare will fetch fresh copies of everything from your server, so your site may be slower for a few minutes.";
            if !me.app.ask(Some(&me.zone), Question { title: &format!("Clear the cache for {}?", me.zone.name), message, yes: "Clear cache", danger: false, acknowledge: None }).await {
                return Ok(());
            }
            let id = me.zone.id.clone();
            me.session.ask(move |c| c.purge_cache(&id)).await?;
            me.app.say("Cache cleared.", None);
            Ok(())
        });
    }

    // ---- Restore ---------------------------------------------------------------------------------------------

    fn load_copies(self: &Rc<Self>) {
        self.start(|me| async move {
            let id = me.zone.id.clone();
            let copies = me.session.ask(move |c| c.snapshots(&id)).await?;
            let rows = copies.into_iter().enumerate().map(|(at, copy)| {
                let time = long_time(&copy["time"]);
                let row = ui::icon_row("document-open-recent-symbolic", &time, &format!("{}{}", count(copy["count"].as_u64().unwrap_or(0) as usize, "record"), if at == 0 { ", latest" } else { "" }));
                if at > 0 && me.zone.can_edit() {
                    let again = me.clone();
                    row.add_suffix(&ui::button("Compare", Some(&time), move || again.restore(&copy)));
                }
                row
            });
            me.copies.show([ui::group("", "This PC keeps a copy of your records each time the app sees a change, including changes made elsewhere. Pick one to see what's different before going back.", rows).upcast()]);
            Ok(())
        });
    }

    fn restore(self: &Rc<Self>, copy: &Value) {
        let (id, when) = (text(copy, "id").to_string(), short_time(&copy["time"]));
        self.start(move |me| async move {
            let (zone, wanted) = (me.zone.id.clone(), id.clone());
            let diff = me.session.ask(move |c| c.compare(&zone, &wanted)).await?;
            let mut lines = diff_lines(&diff, &me.zone, ["Add back", "Change", "Delete"]);
            let (n, skipped) = (lines.len(), dialogs::skipped_lines(&diff, &me.zone));
            if n == 0 {
                let message = if skipped.is_empty() { "Your records already match that copy." } else { "The only differences are in records Cloudflare manages, which this app can't restore." };
                dialogs::tell(&me.app, "There's nothing to change", message).await;
                return Ok(());
            }
            if !skipped.is_empty() {
                lines.push(format!("Different, but managed by Cloudflare, so this app can't restore them:\n{}", skipped.join("\n")));
            }
            let question = Question { title: &format!("Go back to how {} was on {when}?", me.zone.name), message: &lines.join("\n\n"), yes: &format!("Make {}", count(n, "change")), danger: true, acknowledge: None };
            if !me.app.ask(Some(&me.zone), question).await {
                return Ok(());
            }
            let (zone, fingerprint) = (me.zone.id.clone(), text(&diff, "fingerprint").to_string());
            let reply = me.session.ask(move |c| c.restore(&zone, &id, &fingerprint)).await;
            if let Ok(reply) = &reply {
                me.app.say(&format!("Restored to {when}."), me.undo(text(reply, "history_id"), &me.zone));
            }
            me.reload().await;
            me.load_copies();
            reply.map(drop)
        });
    }
}

impl Page for Rc<ZonePage> {
    fn widget(&self) -> adw::NavigationPage {
        self.page.clone()
    }

    fn zone_changed(&self, zone: &Rc<Zone>) {
        if Rc::ptr_eq(zone, &self.zone) {
            self.show();
        }
    }

    fn act(&self, what: &str) {
        match what {
            "add" => self.edit(None, Value::Null),
            "refresh" => self.refresh(),
            _ => {
                self.stack.set_visible_child_name("records");
                self.filter.grab_focus();
            }
        }
    }

    fn zone(&self) -> Option<Rc<Zone>> {
        Some(self.zone.clone())
    }
}
