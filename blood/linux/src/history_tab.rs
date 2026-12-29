//! The History tab of the task panel: the list of changes and the way back to an old value.

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use gtk::prelude::*;
use gtk::{accessible, glib};
use gtk4 as gtk;

use crate::bridge::Change;
use crate::history::{self, Now};
use crate::icons::{self, Icon};
use crate::panel::Parts;
use crate::state::Settled;
use crate::ui::App;
use crate::widgets::{self, label, paragraph, vbox};

/// So many entries at first, and again so many with each "Show older changes".
const PAGE: usize = 100;

pub struct HistoryList {
    pub root: gtk::ScrolledWindow,
    rows: gtk::Box,
    older: gtk::Button,
    /// The version of the data that was read, or none yet.
    version: Cell<Option<u64>>,
    changes: RefCell<Vec<Change>>,
    offers: RefCell<Vec<bool>>,
    /// The unsaved fields, which the buttons mention.
    unsaved: RefCell<Vec<&'static str>>,
    shown: Cell<usize>,
}

impl HistoryList {
    pub fn new() -> Self {
        let rows = gtk::Box::builder()
            .orientation(gtk::Orientation::Vertical)
            .accessible_role(gtk::AccessibleRole::List)
            .build();
        rows.update_property(&[accessible::Property::Label("Changes, newest first")]);
        let older = widgets::text_button("Show older changes", "bb-secondary");
        older.set_halign(gtk::Align::Start);
        older.set_visible(false);
        let content = vbox(6);
        content.add_css_class("bb-history");
        content.append(&rows);
        content.append(&older);
        let root = gtk::ScrolledWindow::builder()
            .hscrollbar_policy(gtk::PolicyType::Never)
            .vexpand(true)
            .child(&content)
            .build();
        Self {
            root,
            rows,
            older,
            version: Cell::new(None),
            changes: RefCell::default(),
            offers: RefCell::default(),
            unsaved: RefCell::default(),
            shown: Cell::new(PAGE),
        }
    }
}

/// `Nov 18, 2026 at 16:12`, in the user's time zone.
pub fn date_and_time(at: i64) -> String {
    glib::DateTime::from_unix_local(at / 1000)
        .and_then(|at| at.format("%b %-d, %Y at %H:%M"))
        .map(|text| text.to_string())
        .unwrap_or_default()
}

/// Text that wraps to the width of the panel and never asks for more.
fn wrapped(text: &str, class: &str) -> gtk::Label {
    let text = paragraph(text, class);
    text.set_max_width_chars(1);
    text.set_hexpand(true);
    text
}

fn nothing(title: &str, hint: &str) -> gtk::Box {
    let empty = vbox(8);
    empty.add_css_class("bb-history-empty");
    empty.append(&icons::icon(Icon::Clock));
    for (text, class) in [(title, "bb-change-field"), (hint, "bb-change-source")] {
        let line = wrapped(text, class);
        line.set_xalign(0.5);
        line.set_justify(gtk::Justification::Center);
        empty.append(&line);
    }
    empty
}

impl App {
    pub fn connect_history(self: &Rc<Self>, parts: &Parts) {
        let app = Rc::clone(self);
        parts.history.older.connect_clicked(move |_| {
            let Some(parts) = app.panel.parts() else {
                return;
            };
            let list = &parts.history;
            let last = list.rows.last_child();
            let from = list.shown.replace(list.shown.get() + PAGE);
            app.add_rows(&parts, from);
            // On to the first of the new ones that has a button.
            let mut next = last.and_then(|row| row.next_sibling());
            while let Some(row) = next {
                if row.child_focus(gtk::DirectionType::TabForward) {
                    return;
                }
                next = row.next_sibling();
            }
            parts.focus_tab();
        });
    }

    /// Reads and shows the history, unless it is what the list was made from.
    pub fn update_history(self: &Rc<Self>, parts: &Parts) {
        let list = &parts.history;
        let version = self.state.borrow().data_version;
        let unsaved = parts.unsaved();
        if list.version.get() == Some(version) && *list.unsaved.borrow() == unsaved {
            return;
        }
        list.unsaved.replace(unsaved);
        let Some(bridge) = self.bridge_or_error() else {
            return;
        };
        let read = bridge.task_history(&parts.content.task.id);
        widgets::clear(&list.rows);
        list.older.set_visible(false);
        match read {
            Ok(changes) => {
                list.version.set(Some(version));
                let offers = history::offers(&changes, parts.content.now());
                list.changes.replace(changes);
                list.offers.replace(offers);
                if list.changes.borrow().is_empty() {
                    list.rows.append(&nothing(
                        "No changes yet",
                        "Edits by you and by agents show up here, newest first.",
                    ));
                }
                self.add_rows(parts, 0);
            }
            Err(err) => {
                list.version.set(None);
                list.rows.append(&nothing(
                    "No history to show",
                    "It could not be read from the data file.",
                ));
                self.show_bridge_error(&err);
            }
        }
    }

    /// Adds the rows from number `from` up to as many as should be shown.
    fn add_rows(self: &Rc<Self>, parts: &Parts, from: usize) {
        let list = &parts.history;
        let (changes, offers) = (list.changes.borrow(), list.offers.borrow());
        let unsaved = list.unsaved.borrow();
        let entries = changes.iter().zip(offers.iter());
        for (change, offered) in entries.take(list.shown.get()).skip(from) {
            let row = self.change_row(change, *offered, parts.content.now(), &unsaved);
            list.rows.append(&row);
        }
        list.older.set_visible(changes.len() > list.shown.get());
    }

    fn change_row(
        self: &Rc<Self>,
        change: &Change,
        offered: bool,
        now: Now,
        unsaved: &[&str],
    ) -> gtk::Box {
        let row = gtk::Box::builder()
            .spacing(8)
            .accessible_role(gtk::AccessibleRole::ListItem)
            .build();
        row.add_css_class("bb-change");
        let text = vbox(1);
        let headline = history::headline(change);
        text.append(&wrapped(&headline, "bb-change-field"));
        if let Some(short) = history::values(change, false) {
            let line = wrapped(&short, "bb-change-values");
            text.append(&line);
            if history::values(change, true).is_some_and(|whole| whole != short) {
                text.append(&show_all_button(change, line, short, &headline));
            }
        }
        let source = history::source(change);
        if !source.is_empty() {
            text.append(&wrapped(&source, "bb-change-source"));
        }
        text.append(&label(&date_and_time(change.at), "bb-change-time"));
        row.append(&text);
        if offered {
            let what = history::restore_text(change, now, unsaved);
            let restore = widgets::icon_button(Icon::Restore, &what);
            restore.set_valign(gtk::Align::Start);
            let app = Rc::clone(self);
            let (id, field) = (change.change.clone(), change.field.clone());
            restore.connect_clicked(move |_| app.restore_value(&id, &field));
            row.append(&restore);
        }
        row
    }

    fn restore_value(self: &Rc<Self>, change: &str, field: &str) {
        let Some(bridge) = self.bridge_or_error() else {
            return;
        };
        if let Err(err) = bridge.undo_change(change) {
            self.show_bridge_error(&err);
            return;
        }
        self.clear_error();
        self.panel.settle(Settled::Field(field.to_string()));
        self.refresh_from_core();
        if let Some(parts) = self.panel.parts() {
            // The new entry is at the top of the list, right below.
            parts.focus_tab();
            self.window.announce(
                &parts.content.now().sentence(field),
                gtk::AccessibleAnnouncementPriority::Medium,
            );
        }
    }
}

fn show_all_button(
    change: &Change,
    line: gtk::Label,
    short: String,
    headline: &str,
) -> gtk::Button {
    let button = widgets::text_button("Show all", "bb-secondary");
    button.set_halign(gtk::Align::Start);
    let name = format!("Show all of {headline}");
    button.update_property(&[accessible::Property::Label(&name)]);
    button.update_state(&[accessible::State::Expanded(Some(false))]);
    let change = change.clone();
    let open = Cell::new(false);
    button.connect_clicked(move |button| {
        open.set(!open.get());
        let whole = open.get().then(|| history::values(&change, true)).flatten();
        line.set_text(whole.as_deref().unwrap_or(&short));
        if let Some(face) = button.child().and_downcast::<gtk::Label>() {
            face.set_text(if open.get() { "Show less" } else { "Show all" });
        }
        button.update_state(&[accessible::State::Expanded(Some(open.get()))]);
    });
    button
}
