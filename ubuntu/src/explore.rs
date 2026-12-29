//! Cloudflare's full list of features, for people who know what they need.
use crate::app::{App, Page};
use crate::dialogs::Question;
use crate::session::Session;
use crate::shown::{count, text, words};
use crate::ui::{self, spawn};
use adw::prelude::*;
use dnscore::catalog;
use gtk::accessible::Property;
use gtk::{gio, glib};
use serde_json::{Value, json};
use std::cell::RefCell;
use std::collections::BTreeMap;
use std::rc::Rc;

const MOST: usize = 300;
const LONGEST: usize = 200_000;
const SCOPES: [&str; 3] = ["For a domain", "For your account", "General"];

pub fn pretty(value: &Value) -> String {
    serde_json::to_string_pretty(value).unwrap_or_default()
}

fn verb(operation: &Value) -> &'static str {
    match text(operation, "method") { "GET" => "View", "POST" => "Add or run", "DELETE" => "Delete", _ => "Change" }
}

fn scope(operation: &Value) -> usize {
    let path = text(operation, "path");
    if path.starts_with("/zones") { 0 } else if path.starts_with("/accounts") { 1 } else { 2 }
}

type Read = Rc<dyn Fn() -> String>;
/// A part of the path: its name, what a question calls it, and its value.
type Param = (String, String, Read);

pub struct ExplorePage {
    app: Rc<App>,
    session: Rc<Session>,
    page: adw::NavigationPage,
    pages: adw::NavigationView,
    search: gtk::SearchEntry,
    list: ui::Sheet,
    operations: RefCell<Rc<Vec<Value>>>,
}

impl ExplorePage {
    pub fn new(app: &Rc<App>) -> Rc<Self> {
        let search = gtk::SearchEntry::builder().placeholder_text("Search, such as firewall or redirect").build();
        search.update_property(&[Property::Label("Search features")]);
        let list = ui::Sheet::new();
        let pages = adw::NavigationView::new();
        let content = gtk::Box::builder().orientation(gtk::Orientation::Vertical).build();
        content.append(&adw::Clamp::builder().maximum_size(760).margin_top(12).margin_start(12).margin_end(12).child(&search).build());
        content.append(&list.widget);
        pages.add(&app.frame("All features (advanced)", &adw::HeaderBar::new(), &content));
        let me = Rc::new(Self { app: app.clone(), session: app.session().expect("an open account"), page: adw::NavigationPage::new(&pages, "All features"), pages, search, list, operations: RefCell::default() });
        me.search.connect_search_changed({
            let me = me.clone();
            move |_| me.show()
        });
        me.list.wait();
        spawn({
            let me = me.clone();
            async move {
                let all = gio::spawn_blocking(|| serde_json::from_str::<Vec<Value>>(catalog::JSON).unwrap_or_default()).await.unwrap_or_default();
                *me.operations.borrow_mut() = Rc::new(all);
                me.show();
            }
        });
        me
    }

    fn show(self: &Rc<Self>) {
        let typed = self.search.text().trim().to_lowercase();
        let all = self.operations.borrow().clone();
        if typed.is_empty() {
            let mut groups: BTreeMap<(usize, String), (String, usize)> = BTreeMap::new();
            let mut scopes: BTreeMap<&str, usize> = BTreeMap::new();
            for o in all.iter() {
                let least = scopes.entry(text(o, "group")).or_insert(2);
                *least = scope(o).min(*least);
            }
            for o in all.iter() {
                let name = text(o, "group");
                groups.entry((scopes[name], name.to_lowercase())).or_insert_with(|| (name.into(), 0)).1 += 1;
            }
            let rows = groups.into_iter().map(|((scope, _), (name, n))| {
                let me = self.clone();
                ui::link_row(&words(&name), &format!("{}, {}", SCOPES[scope], count(n, "action")), move || me.open_group(&name))
            });
            let about = "Viewing is always safe, and every change asks you first. Results appear as Cloudflare sends them. Plans, payments and domain purchases are only on Cloudflare's website.";
            self.list.show([ui::group("", about, rows).upcast()]);
            return;
        }
        let mut found: Vec<&Value> = all.iter().filter(|o| {
            let whole = format!("{} {} {}", text(o, "title"), text(o, "group"), text(o, "path")).to_lowercase();
            typed.split_whitespace().all(|w| whole.contains(w))
        }).collect();
        found.sort_by_key(|o| !text(o, "title").to_lowercase().contains(&typed));
        let rows: Vec<_> = found.into_iter().take(MOST).map(|o| self.line(o, true)).collect();
        self.list.show([if rows.is_empty() { ui::text_group("Nothing found.") } else { ui::group("", "", rows) }.upcast()]);
    }

    fn line(self: &Rc<Self>, operation: &Value, with_group: bool) -> adw::ActionRow {
        let (me, chosen) = (self.clone(), operation.clone());
        let detail = if with_group { format!("{}, {}", verb(operation), text(operation, "group")) } else { verb(operation).into() };
        ui::link_row(text(operation, "title"), &detail, move || me.open(&chosen))
    }

    fn open_group(self: &Rc<Self>, name: &str) {
        let sheet = ui::Sheet::new();
        sheet.show([ui::group("", "", self.operations.borrow().iter().filter(|o| text(o, "group") == name).map(|o| self.line(o, false))).upcast()]);
        self.pages.push(&self.app.frame(&words(name), &adw::HeaderBar::new(), &sheet.widget));
    }

    // ---- One action ---------------------------------------------------------------------------

    fn open(self: &Rc<Self>, operation: &Value) {
        let (path, method) = (text(operation, "path").to_string(), text(operation, "method").to_string());
        let read_only = method == "GET";
        let sheet = ui::Sheet::new();
        let needs: Vec<_> = operation["needs"].as_array().into_iter().flatten().filter_map(Value::as_str).collect();
        let about = [text(operation, "help").to_string(), if needs.is_empty() { String::new() } else { format!("Needs one of these permissions: {}", needs.join(", ")) }]
            .into_iter().filter(|t| !t.is_empty()).collect::<Vec<_>>().join("\n\n");
        let mut groups: Vec<gtk::Widget> = Vec::new();
        self.pages.push(&self.app.frame(text(operation, "title"), &adw::HeaderBar::new(), &sheet.widget));
        if operation["upload"] == true {
            sheet.show([ui::text_group("This needs a file, which the app can't send yet. Use the Cloudflare website for it.").upcast()]);
            return;
        }

        // What each part of the path can be: a choice when the app knows, or else a box.
        let mut params: Vec<Param> = Vec::new();
        let fill = ui::group("", &about, [] as [gtk::Widget; 0]);
        let mut names: Vec<&str> = path.split('{').skip(1).filter_map(|p| p.split('}').next()).collect();
        names.dedup();
        for name in names {
            let first = |kind: &str| path.starts_with(&format!("/{kind}/{{{name}}}"));
            let known: Option<(&str, Vec<(String, String)>)> = if first("zones") {
                Some(("Domain", self.session.zones.iter().map(|z| (z.name.clone(), z.id.clone())).collect()))
            } else if first("accounts") {
                let mut all: Vec<_> = self.session.zones.iter().map(|z| (z.account_name(), z.account_id())).filter(|a| !a.1.is_empty()).collect();
                all.sort();
                all.dedup();
                Some(("Account", all))
            } else { None };
            let (title, read): (String, Read) = match known {
                Some((title, choices)) => {
                    let row = ui::choices(title, &choices.iter().map(|c| c.0.clone()).collect::<Vec<_>>(), 0);
                    fill.add(&row);
                    (title.into(), Rc::new(move || choices.get(row.selected() as usize).map(|c| c.1.clone()).unwrap_or_default()))
                }
                None => {
                    let row = ui::entry(&words(name), "");
                    fill.add(&row);
                    (words(name), Rc::new(move || row.text().trim().to_string()))
                }
            };
            params.push((name.into(), title, read));
        }
        let mut query: Vec<(String, adw::EntryRow)> = Vec::new();
        let options = adw::ExpanderRow::builder().title("More options").build();
        let mut optional = false;
        for option in operation["query"].as_array().into_iter().flatten() {
            let name = text(option, "name");
            let row = ui::entry(&words(name), "");
            if let Some(help) = option["help"].as_str() {
                row.set_tooltip_text(Some(help));
            }
            if option["required"] == true { fill.add(&row) } else {
                options.add_row(&row);
                optional = true;
            }
            query.push((name.into(), row));
        }
        if optional {
            fill.add(&options);
        }
        groups.push(fill.upcast());
        let body = operation.get("body").map(|example| {
            let (widget, buffer) = ui::code(&pretty(example), "Details to send (JSON)", true);
            let group = ui::text_group("Details to send (JSON). Replace the example values with your own.");
            group.add(&widget);
            groups.push(group.upcast());
            buffer
        });
        let run = gtk::Button::builder().label(if read_only { "View" } else { "Review" }).css_classes(["suggested-action", "pill"]).halign(gtk::Align::Center).build();
        let result = gtk::Box::builder().orientation(gtk::Orientation::Vertical).spacing(12).build();
        groups.extend([run.clone().upcast(), result.clone().upcast()]);
        sheet.show(groups);

        let (me, title) = (self.clone(), text(operation, "title").to_string());
        let (params, query) = (Rc::new(params), Rc::new(query));
        run.connect_clicked(move |run| {
            let typed = body.as_ref().map(ui::text_of).unwrap_or_default();
            let (me, run, result, params, query) = (me.clone(), run.clone(), result.clone(), params.clone(), query.clone());
            let (path, method, title) = (path.clone(), method.clone(), title.clone());
            while let Some(old) = result.first_child() {
                result.remove(&old);
            }
            spawn(async move {
                let say = |message: &str, classes: &[&str]| result.append(&ui::label(message, classes));
                let send = match typed.trim() {
                    "" => Value::Null,
                    typed => match serde_json::from_str(typed) {
                        Ok(send) => send,
                        Err(_) => return say("The details aren't valid JSON. Check for a missing quote, comma or bracket.", &["error"]),
                    },
                };
                if !read_only && !me.review(&title, &method, &path, &params, typed.trim()).await {
                    return;
                }
                run.set_sensitive(false);
                let values: Value = params.iter().map(|(name, _, read)| (name.clone(), json!(read()))).collect::<serde_json::Map<_, _>>().into();
                let options: Value = query.iter().map(|(name, row)| (name.clone(), json!(row.text().as_str()))).collect::<serde_json::Map<_, _>>().into();
                let reply = me.session.ask(move |c| c.request(&method, &path, &values, &options, &send)).await;
                run.set_sensitive(true);
                let reply = match reply {
                    Ok(reply) => reply,
                    Err(e) => return say(&e.message, &["error"]),
                };
                let found = &reply["result"];
                say(&match found.as_array() {
                    Some(all) if all.is_empty() => "Nothing set up yet.".into(),
                    Some(all) => format!("{} found.", reply["result_info"]["total_count"].as_u64().unwrap_or(all.len() as u64)),
                    None => if read_only { "Loaded.".into() } else { "Done.".to_string() },
                }, &["heading"]);
                if !found.is_null() && found.as_array().is_none_or(|a| !a.is_empty()) {
                    let mut words = pretty(found);
                    if words.len() > LONGEST {
                        words = words.chars().take(LONGEST).collect::<String>() + "\n... shortened";
                    }
                    result.append(&ui::code(&words, "Result", false).0);
                }
            });
        });
    }

    async fn review(&self, title: &str, method: &str, path: &str, params: &[Param], body: &str) -> bool {
        let named = |id: &str| self.session.zones.iter().find_map(|z| if z.id == id { Some(z.name.clone()) } else if z.account_id() == id { Some(z.account_name()) } else { None }).unwrap_or_else(|| id.into());
        let what: String = params.iter().map(|(_, title, read)| format!("{title}: {}\n", named(&read()))).collect();
        let delete = method == "DELETE";
        glib::g_debug!("opsdesk-ns", "asking about {method} {path}");
        self.app.ask(None, Question {
            title: &format!("{title}?"), message: format!("{what}\n{body}\n\nThis changes your live Cloudflare account, and some features cost extra.").trim(),
            yes: if delete { "Delete" } else { "Make this change" }, danger: delete, acknowledge: delete.then_some("I understand this can't be undone automatically."),
        }).await
    }
}

impl Page for Rc<ExplorePage> {
    fn widget(&self) -> adw::NavigationPage {
        self.page.clone()
    }

    fn act(&self, what: &str) {
        if what == "filter" {
            self.search.grab_focus();
        }
    }
}
