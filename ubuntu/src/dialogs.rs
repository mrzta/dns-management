//! Questions and forms. Every one of them names the account at the top, so nobody changes the wrong one.
use crate::app::App;
use crate::session::{Session, Zone};
use crate::shown::{Row, can_proxy, count, short_name, text, ttl_text, words};
use crate::ui;
use adw::prelude::*;
use dnscore::{Error, Kind};
use serde_json::{Value, json};
use std::cell::RefCell;
use std::rc::Rc;

/// The account, and text that scrolls when it is long.
fn body(app: &App, message: &str) -> gtk::Box {
    let column = gtk::Box::builder().orientation(gtk::Orientation::Vertical).spacing(12).build();
    if let Some(account) = app.session().and_then(|s| s.account.borrow().clone()) {
        column.append(&ui::chip(&account));
    }
    let words = ui::label(message, &[]);
    words.set_selectable(true);
    words.set_can_focus(false);
    column.append(&gtk::ScrolledWindow::builder().child(&words).hscrollbar_policy(gtk::PolicyType::Never).propagate_natural_height(true).max_content_height(360).build());
    column
}

pub async fn tell(app: &App, title: &str, message: &str) {
    let dialog = adw::AlertDialog::new(Some(title), None);
    dialog.add_response("close", "Close");
    dialog.set_content_width(480);
    dialog.set_extra_child(Some(&body(app, message)));
    dialog.choose_future(Some(&app.window)).await;
}

pub struct Question<'a> {
    pub title: &'a str,
    pub message: &'a str,
    pub yes: &'a str,
    /// Shown in red.
    pub danger: bool,
    /// Has to be ticked first.
    pub acknowledge: Option<&'a str>,
}

/// Asks before something risky. Pressing Enter or Escape always cancels.
pub async fn confirm(app: &App, question: Question<'_>) -> bool {
    let dialog = adw::AlertDialog::new(Some(question.title), None);
    dialog.add_responses(&[("cancel", "Cancel"), ("yes", question.yes)]);
    dialog.set_response_appearance("yes", if question.danger { adw::ResponseAppearance::Destructive } else { adw::ResponseAppearance::Suggested });
    dialog.set_default_response(Some("cancel"));
    dialog.set_close_response("cancel");
    dialog.set_content_width(480);
    let content = body(app, question.message);
    if let Some(words) = question.acknowledge {
        let check = gtk::CheckButton::with_label(words);
        dialog.set_response_enabled("yes", false);
        let dialog = dialog.clone();
        check.connect_toggled(move |c| dialog.set_response_enabled("yes", c.is_active()));
        content.append(&check);
    }
    dialog.set_extra_child(Some(&content));
    dialog.choose_future(Some(&app.window)).await == "yes"
}

/// What to do about changes made outside the app.
pub enum Outside {
    Fine,
    Restore,
    Later,
}

pub async fn outside(app: &App, zone: &str, changes: &str) -> Outside {
    let dialog = adw::AlertDialog::new(Some(&format!("Changed outside this app: {zone}")), None);
    dialog.add_responses(&[("later", "Decide later"), ("restore", "Open Restore"), ("fine", "These are fine")]);
    dialog.set_default_response(Some("later"));
    dialog.set_close_response("later");
    dialog.set_content_width(520);
    dialog.set_extra_child(Some(&body(app, changes)));
    match dialog.choose_future(Some(&app.window)).await.as_str() {
        "fine" => Outside::Fine,
        "restore" => Outside::Restore,
        _ => Outside::Later,
    }
}

/// A form in a dialog of its own, with Cancel and a button that does the work. It stays open while that fails.
struct Form {
    dialog: adw::Dialog,
    problem: adw::Banner,
    save: gtk::Button,
    page: adw::PreferencesPage,
}

impl Form {
    fn new(app: &App, title: &str, save: &str) -> Self {
        let cancel = gtk::Button::with_label("Cancel");
        let save = gtk::Button::builder().label(save).css_classes(["suggested-action"]).build();
        let account = app.session().and_then(|s| s.account.borrow().clone()).map(|a| a.name).unwrap_or_default();
        let header = adw::HeaderBar::builder().show_start_title_buttons(false).show_end_title_buttons(false).title_widget(&adw::WindowTitle::new(title, &account)).build();
        header.pack_start(&cancel);
        header.pack_end(&save);
        let problem = adw::Banner::builder().use_markup(false).build();
        let page = adw::PreferencesPage::new();
        let view = adw::ToolbarView::new();
        view.add_top_bar(&header);
        view.add_top_bar(&problem);
        view.set_content(Some(&page));
        let dialog = adw::Dialog::builder().title(title).content_width(520).content_height(600).child(&view).default_widget(&save).build();
        cancel.connect_clicked({
            let dialog = dialog.clone();
            move |_| { dialog.close(); }
        });
        Self { dialog, problem, save, page }
    }

    /// Runs `work` when the person agrees. `None` keeps the form open for another try.
    async fn ask<T: 'static, F: Future<Output = Result<T, Error>>>(self, app: &App, work: impl Fn() -> F + 'static) -> Option<T> {
        let (answer, answered) = async_channel::bounded(1);
        self.dialog.connect_closed({
            let answer = answer.clone();
            move |_| { let _ = answer.try_send(None); }
        });
        let work = Rc::new(work);
        self.save.connect_clicked({
            let (dialog, problem) = (self.dialog.clone(), self.problem.clone());
            move |save| {
                let (work, dialog, problem, save, answer) = (work.clone(), dialog.clone(), problem.clone(), save.clone(), answer.clone());
                save.set_sensitive(false);
                problem.set_revealed(false);
                let task = async move {
                    match work().await {
                        Ok(result) => {
                            let _ = answer.try_send(Some(result));
                            dialog.close();
                        }
                        Err(e) => {
                            problem.set_title(&e.message);
                            problem.set_revealed(true);
                        }
                    }
                    save.set_sensitive(true);
                };
                // The form and what it fills in live as long as the dialog.
                gtk::glib::spawn_future_local(task);
            }
        });
        self.dialog.present(Some(&app.window));
        answered.recv().await.ok().flatten()
    }
}

// ---- One record ------------------------------------------------------------------------

/// Type, what it is for, what its value is called, and an example.
const KINDS: [(&str, &str, &str); 8] = [
    ("A", "Points a name to a server's IPv4 address.", "IPv4 address"),
    ("AAAA", "Points a name to a server's IPv6 address.", "IPv6 address"),
    ("CNAME", "Makes a name an alias of another name.", "Target name"),
    ("MX", "Says which server receives email.", "Mail server"),
    ("TXT", "Holds text, often to prove ownership or protect email.", "Text"),
    ("NS", "Hands a subdomain to other nameservers.", "Nameserver"),
    ("CAA", "Limits who may issue certificates for this domain.", ""),
    ("SRV", "Tells apps where to find a service, such as _sip._tcp.", ""),
];

/// Types made of several fields. The kind of each default decides how input is read.
fn structured(kind: &str) -> Value {
    match kind {
        "CAA" => json!({"flags": 0, "tag": "issue", "value": ""}),
        "SRV" => json!({"priority": 10, "weight": 5, "port": 443, "target": ""}),
        _ => Value::Null,
    }
}

/// Until the name is edited, a record keeps exactly the one it has, however odd it looks.
fn full_name(typed: &str, first: &str, record: &Value, zone: &Zone) -> String {
    if !record["name"].is_null() && typed == first {
        return text(record, "name").into();
    }
    let typed = typed.trim().trim_end_matches('.');
    let lower = typed.to_lowercase();
    let (name, dns) = (zone.name.to_lowercase(), zone.dns_name.to_lowercase());
    if lower.is_empty() || lower == "@" || lower == name || lower == dns {
        zone.name.clone()
    } else if lower.ends_with(&format!(".{name}")) || lower.ends_with(&format!(".{dns}")) {
        typed.into()
    } else {
        format!("{typed}.{}", zone.name)
    }
}

/// Adds or edits a record. The answer is the history entry, for Undo.
/// @param record The one to edit, or what to fill in for a new one.
pub async fn record(app: &App, session: Rc<Session>, zone: Rc<Zone>, record: Value, is_new: bool) -> Option<String> {
    let form = Form::new(app, if is_new { "Add record" } else { "Edit record" }, if is_new { "Add" } else { "Save" });
    let first_kind = record["type"].as_str().unwrap_or("A").to_string();
    let mut kinds: Vec<String> = KINDS.iter().map(|k| k.0.to_string()).collect();
    if !kinds.contains(&first_kind) {
        kinds.push(first_kind.clone());
    }
    let mut ttls = vec![1, 60, 300, 3600, 86400];
    let first_ttl = record["ttl"].as_u64().unwrap_or(1);
    if !ttls.contains(&first_ttl) {
        ttls.push(first_ttl);
    }
    let first_name = record["name"].as_str().map(|n| short_name(n, &zone.dns_name)).unwrap_or_default();

    let kind = ui::choices("Type", &kinds, kinds.iter().position(|k| *k == first_kind).unwrap_or(0));
    kind.set_sensitive(is_new);
    let name = ui::entry("Name (@ for the domain itself, or www)", &first_name);
    let value = ui::entry("", text(&record, "content"));
    let data = gtk::ListBox::builder().css_classes(["boxed-list"]).selection_mode(gtk::SelectionMode::None).build();
    let priority = adw::SpinRow::with_range(0.0, 65535.0, 1.0);
    priority.set_title("Priority");
    priority.set_subtitle("The lowest is tried first");
    priority.set_value(record["priority"].as_f64().unwrap_or(10.0));
    let proxied = adw::SwitchRow::builder().title("Cloudflare proxy").active(record["proxied"] == true).build();
    let ttl = ui::choices("TTL", &ttls.iter().map(|t| if *t == 1 { "Automatic (recommended)".to_string() } else { ttl_text(*t) }).collect::<Vec<_>>(), ttls.iter().position(|t| *t == first_ttl).unwrap_or(0));
    ttl.set_subtitle("How long others remember this record");
    let note = ui::entry("Note (optional)", text(&record, "comment"));
    note.set_max_length(100);

    let main = ui::group("", "", [kind.upcast_ref::<gtk::Widget>(), name.upcast_ref(), value.upcast_ref()].map(Clone::clone));
    let more = ui::group("", "", [data.clone()]);
    let rest = ui::group("", "", [priority.upcast_ref::<gtk::Widget>(), proxied.upcast_ref(), ttl.upcast_ref(), note.upcast_ref()].map(Clone::clone));
    for group in [&main, &more, &rest] {
        form.page.add(group);
    }

    // The fields of types such as SRV: name, box, and whether it holds a number.
    type Fields = Vec<(String, adw::EntryRow, bool)>;
    let fields: Rc<RefCell<Fields>> = Rc::default();
    let show_kind = {
        let (fields, record, value, more, priority, proxied, main) = (fields.clone(), record.clone(), value.clone(), more.clone(), priority.clone(), proxied.clone(), main.clone());
        let kinds = kinds.clone();
        move |row: &adw::ComboRow| {
            let kind = kinds[row.selected() as usize].as_str();
            let (help, called) = KINDS.iter().find(|k| k.0 == kind).map_or(("", "Value"), |k| (k.1, k.2));
            main.set_description(Some(&gtk::glib::markup_escape_text(help)));
            value.set_title(called);
            data.remove_all();
            let source = if record["data"].is_object() { record["data"].clone() } else { structured(kind) };
            *fields.borrow_mut() = source.as_object().into_iter().flatten().map(|(name, start)| {
                let entry = ui::entry(&words(name), start.as_str().map_or_else(|| start.to_string(), str::to_string).as_str());
                data.append(&entry);
                (name.clone(), entry, start.is_number())
            }).collect();
            let several = !fields.borrow().is_empty();
            value.set_visible(!several);
            more.set_visible(several);
            priority.set_visible(kind == "MX");
            proxied.set_visible(can_proxy(kind));
        }
    };
    show_kind(&kind);
    kind.connect_selected_notify(show_kind);

    let show_proxy = |row: &adw::SwitchRow| row.set_subtitle(if row.is_active() { "On: hides your server and speeds up your site" } else { "Off: DNS only, for things like email, FTP and SSH" });
    show_proxy(&proxied);
    proxied.connect_active_notify(show_proxy);

    let name_of = {
        let (zone, record) = (zone.clone(), record.clone());
        move |typed: &str| full_name(typed, &first_name, &record, &zone)
    };
    let show_name = {
        let (rest, name_of) = (rest.clone(), name_of.clone());
        move |row: &adw::EntryRow| rest.set_description(Some(&gtk::glib::markup_escape_text(&format!("For {}", name_of(&row.text())))))
    };
    show_name(&name);
    name.connect_changed(show_name);

    form.ask(app, move || {
        let kind = kinds[kind.selected() as usize].clone();
        let mut new = json!({"type": kind, "name": name_of(&name.text()), "ttl": ttls[ttl.selected() as usize], "comment": note.text().trim()});
        if can_proxy(&kind) {
            new["proxied"] = json!(proxied.is_active());
        }
        if kind == "MX" {
            new["priority"] = json!(priority.value() as u64);
        }
        let read = || -> Result<Value, Error> {
            let mut data = json!({});
            for (name, entry, number) in fields.borrow().iter() {
                let (typed, title) = (entry.text().trim().to_string(), words(name));
                if typed.is_empty() {
                    return Err(Error::new(Kind::Invalid, format!("Fill in \"{title}\".")));
                }
                data[name] = if !number { json!(typed) } else { json!(typed.parse::<i64>().map_err(|_| Error::new(Kind::Invalid, format!("\"{title}\" must be a number.")))?) };
            }
            Ok(data)
        };
        let filled = if fields.borrow().is_empty() { new["content"] = json!(value.text().as_str()); Ok(()) } else { read().map(|d| new["data"] = d) };
        let (session, zone, record) = (session.clone(), zone.id.clone(), record.clone());
        async move {
            filled?;
            let reply = session.ask(move |c| {
                if is_new { c.create_record(&zone, &new) } else { c.update_record(&zone, text(&record, "id"), &new, record["modified_on"].as_str()) }
            }).await?;
            Ok(text(&reply, "history_id").to_string())
        }
    }).await
}

// ---- Copying and email -------------------------------------------------------------------

/// Asks where to copy records to. The answer is which domain, and whether values that point into this one should move too.
pub async fn copy(app: &App, how_many: usize, from: &str, targets: Vec<String>) -> Option<(usize, bool)> {
    let form = Form::new(app, &format!("Copy {}", count(how_many, "record")), "Review changes");
    let target = ui::choices("Copy to", &targets, 0);
    let rewrite = adw::SwitchRow::builder().use_markup(false).title("Move names over").active(true)
        .subtitle(format!("Where a value points to a name in {from}, point it to the same name in the other domain")).build();
    form.page.add(&ui::group("", "", [target.upcast_ref::<gtk::Widget>(), rewrite.upcast_ref()].map(Clone::clone)));
    form.ask(app, move || {
        let answer = (target.selected() as usize, rewrite.is_active());
        async move { Ok(answer) }
    }).await
}

/// Name, title, and where to find it.
type Field = (&'static str, &'static str, &'static str);
const GOOGLE: [Field; 2] = [
    ("dkim", "DKIM key, starts with v=DKIM1 (optional)", "Google Admin console: Apps, Google Workspace, Gmail, Authenticate email."),
    ("verification", "Verification code, starts with google-site-verification= (optional)", "Only needed if Google is still asking you to prove you own the domain."),
];
const MICROSOFT: [Field; 4] = [
    ("mx", "MX address, ends in mail.protection.outlook.com", "Microsoft 365 admin center: Settings, Domains, your domain, DNS records."),
    ("dkim1", "DKIM address for selector1 (optional)", "Microsoft Defender portal: Email authentication settings, DKIM."),
    ("dkim2", "DKIM address for selector2 (optional)", ""),
    ("verification", "Verification code, starts with MS= (optional)", "Only needed if Microsoft is still asking you to prove you own the domain."),
];

/// Asks what a ready-made email setup needs. The answer is the changes to review; nothing has changed yet.
pub async fn email(app: &App, session: Rc<Session>, zone: Rc<Zone>) -> Option<Value> {
    let form = Form::new(app, "Set up email", "Review changes");
    let service = ui::choices("Email service", &["Google Workspace".into(), "Microsoft 365".into()], 0);
    form.page.add(&ui::group("", &format!("Adds the records that let your email service handle mail for {}. You'll see every change before anything happens.", zone.name), [service.clone()]));
    let make = |fields: &[Field]| -> (Vec<(&'static str, adw::EntryRow)>, Vec<adw::PreferencesGroup>) {
        fields.iter().map(|(name, title, place)| {
            let entry = ui::entry(title, "");
            ((*name, entry.clone()), ui::group("", place, [entry]))
        }).unzip()
    };
    let (google, google_groups) = make(&GOOGLE);
    let (microsoft, microsoft_groups) = make(&MICROSOFT);
    for group in google_groups.iter().chain(&microsoft_groups) {
        form.page.add(group);
    }
    let show = move |row: &adw::ComboRow| {
        for group in &google_groups { group.set_visible(row.selected() == 0); }
        for group in &microsoft_groups { group.set_visible(row.selected() == 1); }
    };
    show(&service);
    service.connect_selected_notify(show);
    form.ask(app, move || {
        let (provider, boxes) = if service.selected() == 0 { ("google", &google) } else { ("microsoft", &microsoft) };
        let values: Value = boxes.iter().map(|(name, entry)| (name.to_string(), json!(entry.text().as_str()))).collect::<serde_json::Map<_, _>>().into();
        let (session, id) = (session.clone(), zone.id.clone());
        async move { session.ask(move |c| c.email_setup(&id, provider, &values)).await }
    }).await
}

/// The name and colour of an account.
pub async fn name_and_colour(app: &App, name: &str, colour: usize) -> Option<(String, usize)> {
    let form = Form::new(app, "Name and colour", "Save");
    let name = ui::entry("Name", name);
    name.set_max_length(60);
    let colour = ui::choices("Colour", &ui::COLOURS.map(|c| c.0.to_string()), colour);
    form.page.add(&ui::group("", "", [name.upcast_ref::<gtk::Widget>(), colour.upcast_ref()].map(Clone::clone)));
    form.ask(app, move || {
        let answer = (name.text().trim().to_string(), colour.selected() as usize);
        async move { if answer.0.is_empty() { Err(Error::new(Kind::Invalid, "Give it a name.")) } else { Ok(answer) } }
    }).await
}

/// What a set of changes leaves out, and why.
pub fn skipped_lines(diff: &Value, zone: &Zone) -> Vec<String> {
    diff["skipped"].as_array().into_iter().flatten().map(|s| match s.get("record") {
        Some(record) => format!("{}\n    {}", Row::new(record, zone).line(), text(s, "reason")),
        None => format!("  {}", Row::new(s, zone).line()),
    }).collect()
}
