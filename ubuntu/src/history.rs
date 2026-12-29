//! Every change made with this app on this PC, with Undo where that is possible.
use crate::app::{App, Page};
use crate::dialogs::{self, Question};
use crate::session::{Session, Zone};
use crate::shown::{Row, change_lines, count, describe, diff_lines, history_title, plain_title, short_time, text};
use crate::ui::{self, spawn};
use adw::prelude::*;
use serde_json::Value;
use std::rc::Rc;

const SHOWN: usize = 200;

pub struct HistoryPage {
    app: Rc<App>,
    session: Rc<Session>,
    page: adw::NavigationPage,
    sheet: ui::Sheet,
}

impl HistoryPage {
    pub fn new(app: &Rc<App>) -> Rc<Self> {
        let sheet = ui::Sheet::new();
        let page = app.frame("History and undo", &adw::HeaderBar::new(), &sheet.widget);
        let me = Rc::new(Self { app: app.clone(), session: app.session().expect("an open account"), page, sheet });
        me.sheet.wait();
        me.load();
        me
    }

    fn load(self: &Rc<Self>) {
        let me = self.clone();
        spawn(async move {
            let entries = me.session.ask(|c| Ok(c.history())).await.unwrap_or_default();
            let rows: Vec<_> = entries.iter().filter(|e| text(e, "zone_id").is_empty() || me.zone_of(e).is_some()).take(SHOWN).map(|e| me.row(e)).collect();
            let rows = if rows.is_empty() { vec![ui::row("No changes yet", "")] } else { rows };
            me.sheet.show([ui::group("", "Every change made with this app on this PC. Record, setting and DNSSEC changes can be undone.", rows).upcast()]);
        });
    }

    fn zone_of(&self, entry: &Value) -> Option<Rc<Zone>> {
        self.session.zones.iter().find(|z| entry["zone_id"] == z.id.as_str()).cloned()
    }

    fn row(self: &Rc<Self>, entry: &Value) -> adw::ActionRow {
        let (before, action, state) = (&entry["before"], text(entry, "action"), entry["state"].as_str().unwrap_or("unknown"));
        let (when, undone, error) = (short_time(&entry["time"]), entry["undone"] == true, text(entry, "error"));
        let label = format!("{}, {when}", history_title(entry));
        let Some(zone) = self.zone_of(entry).filter(|_| action != "request") else {
            // A change made from the "All features" page.
            let previous = &before["previous"];
            let outcome = if state != "done" { format!("Didn't finish: {error}") } else {
                format!("Done. This kind of change can't be undone automatically.{}", if previous.is_null() { " Earlier values weren't kept, because they could include secrets." } else { "" })
            };
            let row = ui::icon_row("view-list-symbolic", &history_title(entry), &format!("{when}\n{outcome}"));
            if !previous.is_null() {
                let (app, earlier) = (self.app.clone(), crate::explore::pretty(previous));
                row.add_suffix(&ui::button("Earlier values", Some(&label), move || {
                    let (app, earlier) = (app.clone(), earlier.clone());
                    spawn(async move { dialogs::tell(&app, "Before this change", &earlier).await });
                }));
            }
            return row;
        };
        let several = matches!(action, "batch" | "restore");
        let (icon, title, outcome) = match action {
            "batch" | "restore" => ("view-refresh-symbolic", if before["title"].is_string() { plain_title(entry) } else { format!("Restored {}", zone.name) },
                if undone { "Undone".into() } else if state == "failed" { format!("Didn't work, and nothing was changed: {error}") } else { format!("{} changed together", count(before["count"].as_u64().unwrap_or(0) as usize, "record")) }),
            "outside" => ("dialog-warning-symbolic", plain_title(entry), format!("Seen between {} and now", short_time(&before["since"]))),
            "dnssec" | "setting" => {
                let field = if action == "setting" { "value" } else { "status" };
                (if action == "setting" { "applications-system-symbolic" } else { "security-high-symbolic" }, plain_title(entry),
                    if undone { "Undone".into() } else if state == "done" { format!("{}  →  {}", describe(&before[field]), describe(&entry["after"][field])) } else { format!("Didn't finish: {error}") })
            }
            _ => {
                let record = if action != "create" { before } else if entry["after"].is_null() { &entry["intended"] } else { &entry["after"] };
                let now = if action == "update" { change_lines(&entry["changes"]) } else { Row::new(record, &zone).value };
                (match action { "create" => "list-add-symbolic", "delete" => "user-trash-symbolic", _ => "document-edit-symbolic" }, plain_title(entry), match state {
                    "failed" => format!("Didn't work: {error}"),
                    _ if undone => "Undone".into(),
                    "done" => now,
                    _ => format!("{now}\nCloudflare didn't reply, so this may or may not have worked. Undo checks first."),
                })
            }
        };
        let row = ui::icon_row(icon, &title, &format!("{when}\n{outcome}"));
        if action == "outside" || (several && !before["add"].is_null()) {
            let (app, title, lines) = (self.app.clone(), history_title(entry), diff_lines(before, &zone, ["Added", "Changed", "Deleted"]).join("\n\n"));
            row.add_suffix(&ui::button("Details", Some(&label), move || {
                let (app, title, lines) = (app.clone(), title.clone(), lines.clone());
                spawn(async move { dialogs::tell(&app, &title, &lines).await });
            }));
        }
        let can_undo = match action {
            "outside" | "restore" => false,
            "dnssec" | "setting" => state == "done",
            _ => state != "failed",
        };
        if can_undo && !undone && zone.can_edit() {
            let (me, id, dnssec) = (self.clone(), text(entry, "id").to_string(), action == "dnssec");
            row.add_suffix(&ui::button("Undo", Some(&label), move || me.undo(id.clone(), zone.clone(), dnssec)));
        }
        row
    }

    fn undo(self: &Rc<Self>, id: String, zone: Rc<Zone>, dnssec: bool) {
        let me = self.clone();
        spawn(async move {
            let question = Question {
                title: &format!("Undo the DNSSEC change for {}?", zone.name),
                message: "If you added or removed the DS record where you bought the domain, put that back the way it was first. Otherwise your website and email may stop working.",
                yes: "Undo", danger: true, acknowledge: None,
            };
            if dnssec && !me.app.ask(None, question).await {
                return;
            }
            match me.session.ask(move |c| c.undo(&id)).await {
                Ok(_) => me.app.say("Undone.", None),
                Err(e) => me.app.problem(&e).await,
            }
            me.session.load(&zone).await;
            me.load();
        });
    }
}

impl Page for Rc<HistoryPage> {
    fn widget(&self) -> adw::NavigationPage {
        self.page.clone()
    }

    fn act(&self, what: &str) {
        if what == "refresh" {
            self.load();
        }
    }
}
