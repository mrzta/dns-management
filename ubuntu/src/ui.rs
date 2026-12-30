//! Small building blocks shared by all pages.
use crate::vault::Account;
use adw::prelude::*;
use gtk::accessible::Property;
use gtk::{gdk, glib};
use std::future::Future;

/// A colour for each account, always shown together with its name, to avoid changing the wrong one. The same as in the other apps.
pub const COLOURS: [(&str, &str); 8] = [
    ("Blue", "#0F6CBD"), ("Green", "#2E8B2E"), ("Purple", "#8E6BC8"), ("Orange", "#D9641A"), ("Teal", "#0B8A8E"), ("Pink", "#D0339A"), ("Red", "#D13438"), ("Grey", "#7A8A90"),
];

/// Until the person chooses one, it follows from the id.
pub fn first_colour(id: &str) -> usize {
    usize::from_str_radix(id.get(..4).unwrap_or("0"), 16).unwrap_or(0) % COLOURS.len()
}

pub fn style() {
    let mut css = String::from(
        ".dot { border-radius: 999px; min-width: 12px; min-height: 12px; }
        .stripe { min-height: 4px; }
        .badge { background: var(--accent-bg-color); color: var(--accent-fg-color); border-radius: 999px; padding: 0 7px; min-height: 18px; font-size: 0.8em; font-weight: 600; }
        columnview.records > listview > row > cell { padding: 9px 12px; }
        columnview.records > listview > row > cell.actions { padding: 2px 6px; }
        textview.code { padding: 12px; }",
    );
    for (at, (_, colour)) in COLOURS.iter().enumerate() {
        css += &format!(".account-{at} {{ background: {colour}; }}");
    }
    let provider = gtk::CssProvider::new();
    provider.load_from_string(&css);
    if let Some(display) = gdk::Display::default() {
        // The app's own icon, next to the program or in the snap.
        let near = std::env::current_exe().ok().and_then(|p| Some(p.parent()?.parent()?.join("share/icons")));
        if let Some(folder) = near {
            gtk::IconTheme::for_display(&display).add_search_path(folder);
        }
        gtk::style_context_add_provider_for_display(&display, &provider, gtk::STYLE_PROVIDER_PRIORITY_APPLICATION);
    }
}

pub fn spawn(work: impl Future<Output = ()> + 'static) {
    glib::spawn_future_local(work);
}

/// Whichever is ready first. The other one is dropped.
pub async fn first<T>(one: impl Future<Output = T>, other: impl Future<Output = T>) -> T {
    let (mut one, mut other) = (std::pin::pin!(one), std::pin::pin!(other));
    std::future::poll_fn(|context| match one.as_mut().poll(context) {
        std::task::Poll::Pending => other.as_mut().poll(context),
        ready => ready,
    }).await
}

pub fn label(text: &str, classes: &[&str]) -> gtk::Label {
    gtk::Label::builder().label(text).xalign(0.0).wrap(true).wrap_mode(gtk::pango::WrapMode::WordChar).css_classes(classes.iter().map(ToString::to_string).collect::<Vec<_>>()).build()
}

pub fn dot(colour: usize) -> gtk::Box {
    gtk::Box::builder().css_classes(["dot".to_string(), format!("account-{}", colour.min(COLOURS.len() - 1))]).valign(gtk::Align::Center).halign(gtk::Align::Center).build()
}

/// The account's colour and name.
pub fn chip(account: &Account) -> gtk::Box {
    let line = gtk::Box::builder().spacing(8).halign(gtk::Align::Center).build();
    line.append(&dot(account.colour));
    line.append(&label(&account.name, &["dim-label"]));
    line
}

/// @param about What the button belongs to, for screen readers, when a page has several with the same text.
pub fn button(text: &str, about: Option<&str>, click: impl Fn() + 'static) -> gtk::Button {
    let button = gtk::Button::builder().label(text).valign(gtk::Align::Center).build();
    if let Some(about) = about {
        button.reset_relation(gtk::AccessibleRelation::LabelledBy); // or the text on it would win
        button.update_property(&[Property::Label(&format!("{text}: {about}"))]);
    }
    button.connect_clicked(move |_| click());
    button
}

pub fn icon_button(icon: &str, name: &str) -> gtk::Button {
    let button = gtk::Button::builder().icon_name(icon).tooltip_text(name).valign(gtk::Align::Center).build();
    button.update_property(&[Property::Label(name)]);
    button
}

/// A line in a list, with plain text. (Titles would otherwise be read as markup.)
pub fn row(title: &str, detail: &str) -> adw::ActionRow {
    adw::ActionRow::builder().use_markup(false).title(title).subtitle(detail).build()
}

pub fn icon_row(icon: &str, title: &str, detail: &str) -> adw::ActionRow {
    let row = row(title, detail);
    row.add_prefix(&gtk::Image::from_icon_name(icon));
    row
}

/// A line that does something when it is clicked.
pub fn link_row(title: &str, detail: &str, click: impl Fn() + 'static) -> adw::ActionRow {
    let row = row(title, detail);
    row.add_suffix(&gtk::Image::from_icon_name("go-next-symbolic"));
    row.set_activatable(true);
    row.connect_activated(move |_| click());
    row
}

pub fn group(title: &str, about: &str, rows: impl IntoIterator<Item = impl IsA<gtk::Widget>>) -> adw::PreferencesGroup {
    let group = adw::PreferencesGroup::builder().title(glib::markup_escape_text(title)).description(glib::markup_escape_text(about)).build();
    for row in rows {
        group.add(&row);
    }
    group
}

pub fn text_group(text: &str) -> adw::PreferencesGroup {
    group("", text, [] as [gtk::Widget; 0])
}

/// A column of groups that scrolls. It stays where it was when its contents are replaced.
pub struct Sheet {
    pub widget: gtk::ScrolledWindow,
    column: gtk::Box,
}

impl Sheet {
    pub fn new() -> Self {
        let column = gtk::Box::builder().orientation(gtk::Orientation::Vertical).spacing(24).margin_top(24).margin_bottom(24).margin_start(12).margin_end(12).build();
        let clamp = adw::Clamp::builder().maximum_size(760).child(&column).build();
        Self { widget: gtk::ScrolledWindow::builder().hscrollbar_policy(gtk::PolicyType::Never).vexpand(true).child(&clamp).build(), column }
    }

    pub fn show(&self, groups: impl IntoIterator<Item = gtk::Widget>) {
        while let Some(old) = self.column.first_child() {
            self.column.remove(&old);
        }
        for group in groups {
            self.column.append(&group);
        }
    }

    pub fn wait(&self) {
        self.show([adw::Spinner::builder().width_request(32).height_request(32).margin_top(48).build().upcast()]);
    }
}

pub fn entry(title: &str, text: &str) -> adw::EntryRow {
    adw::EntryRow::builder().use_markup(false).title(title).text(text).build()
}

pub fn choices(title: &str, choices: &[String], selected: usize) -> adw::ComboRow {
    let names: Vec<_> = choices.iter().map(String::as_str).collect();
    adw::ComboRow::builder().use_markup(false).title(title).model(&gtk::StringList::new(&names)).selected(selected as u32).build()
}

/// Text in fixed-width letters, such as what Cloudflare sends.
pub fn code(text: &str, name: &str, editable: bool) -> (gtk::ScrolledWindow, gtk::TextBuffer) {
    let buffer = gtk::TextBuffer::builder().text(text).build();
    let view = gtk::TextView::builder().buffer(&buffer).editable(editable).monospace(true).wrap_mode(gtk::WrapMode::WordChar).css_classes(["code"]).accepts_tab(false).build();
    view.update_property(&[Property::Label(name)]);
    (gtk::ScrolledWindow::builder().child(&view).min_content_height(160).max_content_height(420).propagate_natural_height(true).css_classes(["card"]).build(), buffer)
}

pub fn text_of(buffer: &gtk::TextBuffer) -> String {
    buffer.text(&buffer.start_iter(), &buffer.end_iter(), false).into()
}
