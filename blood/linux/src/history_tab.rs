//! The History tab of the task panel: the list of changes and the way back to an old value.

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use gtk::prelude::*;
use gtk::{accessible, glib};
use gtk4 as gtk;

use crate::bridge::Change;
use crate::draft::Settled;
use crate::history;
use crate::icons::{self, Icon};
use crate::panel::Parts;
use crate::ui::App;
use crate::widgets::{self, Anchor, label, vbox, wrapped};

/// So many entries at first, and again so many with each "Show older changes".
const PAGE: usize = 100;

pub struct HistoryList {
    pub root: gtk::ScrolledWindow,
    list: gtk::Box,
    /// Shown instead of rows when there are none.
    nothing: gtk::Box,
    older: gtk::Button,
    rows: RefCell<Vec<Row>>,
    shown: Cell<usize>,
}

struct Row {
    root: gtk::Box,
    change: Change,
    /// What the button does, if there is one.
    offer: RefCell<Option<String>>,
    restore: gtk::Button,
}

impl HistoryList {
    pub fn new() -> Self {
        let list = gtk::Box::builder()
            .orientation(gtk::Orientation::Vertical)
            .accessible_role(gtk::AccessibleRole::List)
            .build();
        list.update_property(&[accessible::Property::Label("Changes, newest first")]);
        let nothing = vbox(0);
        let older = widgets::text_button("Show older changes", "bb-secondary");
        older.set_halign(gtk::Align::Start);
        older.set_visible(false);
        let content = vbox(6);
        content.add_css_class("bb-history");
        content.append(&nothing);
        content.append(&list);
        content.append(&older);
        let root = gtk::ScrolledWindow::builder()
            .hscrollbar_policy(gtk::PolicyType::Never)
            .vexpand(true)
            .child(&content)
            .build();
        Self {
            root,
            list,
            nothing,
            older,
            rows: RefCell::default(),
            shown: Cell::new(PAGE),
        }
    }

    fn show_nothing(&self, title: &str, hint: &str) {
        widgets::clear(&self.nothing);
        self.nothing.append(&nothing(title, hint));
        self.nothing.set_visible(true);
        self.list.set_visible(false);
        self.older.set_visible(false);
    }
}

impl Row {
    fn show_offer(&self, offer: Option<String>) {
        if *self.offer.borrow() != offer {
            self.restore.set_visible(offer.is_some());
            if let Some(what) = &offer {
                icons::name_control(&self.restore, what);
            }
            self.offer.replace(offer);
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
            let from = list.shown.replace(list.shown.get() + PAGE);
            app.update_history(&parts);
            // On to the first of the new ones that has a button.
            let rows = list.rows.borrow();
            if rows.iter().skip(from).any(|row| row.restore.grab_focus()) {
                return;
            }
            drop(rows);
            parts.focus_tab();
        });
    }

    /// Reads and shows the history. An entry that is in the list already stays as it is, except
    /// for what its button offers.
    pub fn update_history(self: &Rc<Self>, parts: &Parts) {
        let list = &parts.history;
        let changes = match self.task_changes(parts) {
            Ok(changes) => changes,
            Err(err) => {
                if list.rows.borrow().is_empty() {
                    let hint = "It could not be read from the data file.";
                    list.show_nothing("No history to show", hint);
                }
                self.show_bridge_error(&err);
                return;
            }
        };
        if changes.is_empty() {
            let hint = "Edits by you and by agents show up here, newest first.";
            list.show_nothing("No changes yet", hint);
            return;
        }
        list.nothing.set_visible(false);
        list.list.set_visible(true);

        let content = parts.content.borrow();
        let (now, unsaved) = (content.now(), parts.unsaved());
        let offers = history::offers(&changes, now);
        let mut before = list.rows.take();
        if let Some(newest) = before.first() {
            // New entries push none out at the end.
            let known = |change: &Change| change.change == newest.change.change;
            let new = changes.iter().position(known).unwrap_or(0);
            list.shown.set(list.shown.get() + new);
        }
        let anchor = Anchor::new(&list.root, &list.list);
        let mut rows = Vec::with_capacity(before.len());
        let mut above = None;
        for (change, offered) in changes.iter().zip(offers).take(list.shown.get()) {
            let row = match before.iter().position(|row| row.change == *change) {
                Some(at) => {
                    // The order never changes, so those before it are gone.
                    for gone in before.drain(..at) {
                        list.list.remove(&gone.root);
                    }
                    before.remove(0)
                }
                None => self.change_row(change),
            };
            row.show_offer(offered.then(|| history::restore_text(change, now, &unsaved)));
            let root = row.root.clone().upcast();
            widgets::place_after(&list.list, &root, above.as_ref());
            above = Some(root);
            rows.push(row);
        }
        for gone in before {
            list.list.remove(&gone.root);
        }
        list.rows.replace(rows);
        list.older.set_visible(changes.len() > list.shown.get());
        if let Some(anchor) = anchor {
            anchor.settle();
        }
    }

    fn change_row(self: &Rc<Self>, change: &Change) -> Row {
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
        let restore = widgets::icon_button(Icon::Restore, "");
        restore.set_valign(gtk::Align::Start);
        restore.set_visible(false);
        let app = Rc::clone(self);
        let (id, field) = (change.change.clone(), change.field.clone());
        restore.connect_clicked(move |_| app.restore_value(&id, &field));
        row.append(&restore);
        Row {
            root: row,
            change: change.clone(),
            offer: RefCell::new(None),
            restore,
        }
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
        self.refresh();
        if let Some(parts) = self.panel.parts() {
            // The new entry is at the top of the list, right below.
            parts.focus_tab();
            self.announce(&parts.content.borrow().now().sentence(field));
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
        let word = if open.get() { "Show less" } else { "Show all" };
        widgets::set_button_text(button, word);
        button.update_state(&[accessible::State::Expanded(Some(open.get()))]);
    });
    button
}
