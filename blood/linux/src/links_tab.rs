//! The Links tab of the task panel, and the unfinished blockers at the top of its Details.

use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::time::{Duration, Instant};

use gtk::prelude::*;
use gtk::{accessible, gdk, gio, glib};
use gtk4 as gtk;

use crate::bridge::Bridge;
use crate::icons::{self, Icon};
use crate::links::{self, End, Entry, Relation, Wanted, is_archived, shown, web_host};
use crate::panel::{Content, Parts, What};
use crate::search::{Item, Places, find_items, whole};
use crate::state::format_bridge_error;
use crate::ui::App;
use crate::waiting::{SignAt, Waiting, show_sign};
use crate::widgets::{self, hbox, label, vbox};

/// So many work items are suggested for what is typed.
const SUGGESTIONS: usize = 5;
/// So many blockers have a row in Details. The Links tab has them all.
const BLOCKERS: usize = 5;
/// The second click of a double click must not go to the row that has just moved there.
const DOUBLE_CLICK: Duration = Duration::from_millis(400);

/// What is typed for a new link of a task, or was when the task was left.
#[derive(Clone)]
pub struct TypedLink {
    pub content: Content,
    relation: Relation,
    text: String,
}

impl TypedLink {
    /// `Link: Blocked by WEB-12`
    pub fn sentence(&self) -> String {
        format!("Link: {} {}", self.relation.label(), shown(&self.text, 60))
    }

    fn is_same(&self, other: &Self) -> bool {
        self.content.task.id == other.content.task.id
            && self.relation == other.relation
            && self.text == other.text
    }

    fn key(&self) -> String {
        format!("{} {}", self.relation.label(), self.text.trim())
    }
}

pub struct LinksPage {
    pub root: gtk::Box,
    form: gtk::Box,
    relation: gtk::DropDown,
    field: gtk::Entry,
    add: gtk::Button,
    suggestions: Suggestions,
    sign: gtk::Label,
    groups: [Group; 4],
    /// Shown instead of the groups when there are no links.
    nothing: gtk::Box,
    rows: RefCell<Vec<Row>>,
    /// The links and the version of the data they were read at.
    read: RefCell<Option<(u64, Rc<Vec<Entry>>)>>,
    reading: Cell<bool>,
}

/// The work items that fit what is typed. The keyboard focus stays in the field.
struct Suggestions {
    root: gtk::Box,
    list: gtk::ListBox,
    items: RefCell<Vec<Item>>,
    places: RefCell<Option<Places>>,
    running: Cell<bool>,
}

struct Group {
    root: gtk::Box,
    list: gtk::Box,
}

struct Row {
    entry: Entry,
    root: gtk::Box,
    /// Opens the linked task.
    open: Option<gtk::Button>,
    remove: gtk::Button,
}

/// The tasks that have to be finished before the open one.
pub struct Blockers {
    pub root: gtk::Box,
    list: gtk::Box,
    more: gtk::Button,
    shown: RefCell<Vec<Item>>,
}

impl Suggestions {
    fn new() -> Self {
        let root = vbox(4);
        root.set_visible(false);
        root.append(&label("Suggestions", "bb-link-heading"));
        let list = gtk::ListBox::new();
        list.set_selection_mode(gtk::SelectionMode::Single);
        list.update_property(&[accessible::Property::Label("Suggestions")]);
        root.append(&list);
        Self {
            root,
            list,
            items: RefCell::default(),
            places: RefCell::default(),
            running: Cell::default(),
        }
    }

    fn show(&self, items: Vec<Item>) {
        if *self.items.borrow() == items {
            return;
        }
        self.list.remove_all();
        for item in &items {
            let row = gtk::ListBoxRow::new();
            row.set_focusable(false);
            row.set_child(Some(&item_line(item)));
            row.update_property(&[accessible::Property::Label(&item.name())]);
            self.list.append(&row);
        }
        self.root.set_visible(!items.is_empty());
        self.items.replace(items);
    }

    /// The one that was chosen with the arrow keys.
    fn selected(&self) -> Option<Item> {
        let at = self.list.selected_row()?.index();
        self.items.borrow().get(at as usize).cloned()
    }
}

impl LinksPage {
    pub fn new() -> Self {
        let form = hbox(6);
        let relation = widgets::select(&Relation::ALL.map(Relation::label), 0, "Kind of link");
        let field = widgets::entry("", "");
        field.set_hexpand(true);
        field.set_width_chars(8);
        let add = widgets::text_button("Add", "bb-primary");
        add.update_property(&[accessible::Property::Label("Add the link")]);
        form.append(&relation);
        form.append(&field);
        form.append(&add);

        let suggestions = Suggestions::new();
        let groups = Relation::ALL.map(|relation| {
            let root = vbox(4);
            root.set_visible(false);
            root.append(&label(relation.label(), "bb-link-heading"));
            let list = gtk::Box::builder()
                .orientation(gtk::Orientation::Vertical)
                .spacing(4)
                .accessible_role(gtk::AccessibleRole::List)
                .build();
            list.update_property(&[accessible::Property::Label(relation.label())]);
            root.append(&list);
            Group { root, list }
        });
        let nothing = widgets::nothing(
            Icon::Link,
            "No links yet",
            "Link a work item that blocks this one, waits for it or relates to it, or add a URL or \
             file as evidence.",
        );
        nothing.set_visible(false);

        let content = vbox(12);
        content.add_css_class("bb-links");
        content.append(&suggestions.root);
        for group in &groups {
            content.append(&group.root);
        }
        content.append(&nothing);
        let scroll = gtk::ScrolledWindow::builder()
            .hscrollbar_policy(gtk::PolicyType::Never)
            .vexpand(true)
            .child(&content)
            .build();
        let root = vbox(0);
        form.add_css_class("bb-link-form");
        root.append(&form);
        let sign = widgets::sign();
        root.append(&sign);
        root.append(&scroll);
        let page = Self {
            root,
            form,
            relation,
            field,
            add,
            suggestions,
            sign,
            groups,
            nothing,
            rows: RefCell::default(),
            read: RefCell::default(),
            reading: Cell::default(),
        };
        page.name_field();
        page
    }

    fn relation(&self) -> Relation {
        let at = self.relation.selected() as usize;
        Relation::ALL
            .get(at)
            .copied()
            .unwrap_or(Relation::BlockedBy)
    }

    /// Says what belongs into the field.
    fn name_field(&self) {
        let (hint, name, how) = match self.relation() {
            Relation::Evidence => ("URL or file path", "URL or file path", ""),
            _ => (
                "Task ID, e.g. WEB-12",
                "Task to link",
                "Type its ID, or words from its title and choose with the arrow keys",
            ),
        };
        self.field.set_placeholder_text(Some(hint));
        self.field.update_property(&[
            accessible::Property::Label(name),
            accessible::Property::Description(how),
        ]);
    }

    /// The text to find suggestions for.
    fn wanted(&self) -> Option<String> {
        let text = self.field.text().trim().to_string();
        (self.relation() != Relation::Evidence && !text.is_empty()).then_some(text)
    }

    fn focus_field(&self) {
        // GTK gives the focus to the text inside, and that is asked about it too.
        if self.field.focus_child().is_none() {
            self.field.grab_focus_without_selecting();
        }
    }
}

impl Blockers {
    pub fn new() -> Self {
        let root = vbox(4);
        root.set_visible(false);
        root.add_css_class("bb-blockers");
        let head = hbox(6);
        head.append(&icons::icon(Icon::Blocked));
        head.append(&label(Relation::BlockedBy.label(), "bb-link-heading"));
        root.append(&head);
        let list = gtk::Box::builder()
            .orientation(gtk::Orientation::Vertical)
            .spacing(4)
            .accessible_role(gtk::AccessibleRole::List)
            .build();
        list.update_property(&[accessible::Property::Label(Relation::BlockedBy.label())]);
        root.append(&list);
        let more = widgets::text_button("", "bb-secondary");
        more.set_halign(gtk::Align::Start);
        root.append(&more);
        Self {
            root,
            list,
            more,
            shown: RefCell::default(),
        }
    }
}

/// A work item on one line: status, id, title and lane.
fn item_line(item: &Item) -> gtk::Box {
    let line = hbox(6);
    line.add_css_class("bb-link-line");
    line.append(&icons::status(item.status()));
    let id = whole(&item.id());
    id.add_css_class("bb-link-id");
    line.append(&id);
    let title = label(&item.task.title, "bb-link-title");
    title.set_hexpand(true);
    line.append(&title);
    let place = label(place(item), "bb-link-place");
    place.set_max_width_chars(14);
    line.append(&place);
    for text in [&id, &title, &place] {
        text.set_valign(gtk::Align::BaselineCenter);
    }
    line
}

fn place(item: &Item) -> &str {
    match is_archived(item) {
        true => "Archived",
        false => item.place(),
    }
}

impl App {
    /// What is typed for new links and not being added already, that of the open task first.
    pub fn typed_links(&self) -> Vec<TypedLink> {
        let open = self.panel.parts().and_then(|parts| typed_link(&parts));
        let kept = self.panel.typed_links.borrow();
        open.into_iter()
            .chain(kept.iter().cloned())
            .filter(|link| {
                let id = link.content.task.id.as_str();
                let typed = link.key();
                !self.is_asked(
                    id,
                    |what| matches!(what, What::Link { typed: t, .. } if *t == typed),
                )
            })
            .collect()
    }

    /// Puts aside what is typed for a new link. Call it before the task's panel goes.
    pub fn keep_typed_link(&self, parts: &Parts) -> Option<TypedLink> {
        let link = typed_link(parts)?;
        self.panel.typed_links.borrow_mut().push(link.clone());
        Some(link)
    }

    /// Fills in what was typed when the task was left.
    fn bring_typed_link_back(&self, parts: &Parts) {
        let mut kept = self.panel.typed_links.borrow_mut();
        let id = parts.task_id();
        let Some(at) = kept.iter().position(|link| link.content.task.id == id) else {
            return;
        };
        let link = kept.remove(at);
        let relation = Relation::ALL.iter().position(|each| *each == link.relation);
        parts
            .links
            .relation
            .set_selected(relation.unwrap_or(0) as u32);
        parts.links.field.set_text(&link.text);
    }

    pub fn connect_links(self: &Rc<Self>, parts: &Rc<Parts>) {
        let page = &parts.links;
        self.bring_typed_link_back(parts);
        page.name_field();
        // The handlers go with the widgets, so they must not hold on to `parts`.
        let with_parts = |act: fn(&Rc<Self>, &Rc<Parts>)| {
            let (app, parts) = (Rc::clone(self), Rc::downgrade(parts));
            move || {
                if let Some(parts) = parts.upgrade() {
                    act(&app, &parts);
                }
            }
        };
        let submit = with_parts(|app, parts| app.submit_link(parts, None));
        let by_button = submit.clone();
        page.add.connect_clicked(move |_| by_button());
        page.field.connect_activate(move |_| submit());
        let suggest = with_parts(Self::suggest);
        let typed = suggest.clone();
        page.field.connect_changed(move |_| typed());
        page.relation.connect_selected_notify(move |_| suggest());
        let name = with_parts(|_, parts| parts.links.name_field());
        page.relation.connect_selected_notify(move |_| name());

        let keys = gtk::EventControllerKey::new();
        let (app, weak) = (Rc::clone(self), Rc::downgrade(parts));
        keys.connect_key_pressed(move |_, key, _, _| {
            let step = match key {
                gdk::Key::Down | gdk::Key::KP_Down => 1,
                gdk::Key::Up | gdk::Key::KP_Up => -1,
                _ => return glib::Propagation::Proceed,
            };
            if let Some(parts) = weak.upgrade() {
                app.choose_suggestion(&parts, step);
            }
            glib::Propagation::Stop
        });
        page.field.add_controller(keys);
        let (app, weak) = (Rc::clone(self), Rc::downgrade(parts));
        page.suggestions.list.connect_row_activated(move |_, row| {
            let Some(parts) = weak.upgrade() else { return };
            let items = parts.links.suggestions.items.borrow();
            let item = items.get(row.index() as usize).cloned();
            drop(items);
            if item.is_some() && !app.is_double_click() {
                app.submit_link(&parts, item);
            }
        });
        let show_all = with_parts(|_, parts| {
            parts.show_links();
            parts.focus_tab();
        });
        parts.blockers.more.connect_clicked(move |_| show_all());
    }

    /// Whether this click comes right after another one that opened, added or removed something, so
    /// that it is the second half of a double click, or comes from a key that is held down.
    pub fn is_double_click(&self) -> bool {
        let before = self.panel.last_click.replace(Some(Instant::now()));
        before.is_some_and(|before| before.elapsed() < DOUBLE_CLICK) || self.watch.key_repeats()
    }

    // Suggestions

    fn choose_suggestion(&self, parts: &Parts, step: i32) {
        let Suggestions { list, items, .. } = &parts.links.suggestions;
        let at = list.selected_row().map_or(-1, |row| row.index()) + step;
        // Above the first one is the field itself.
        let row = (at >= 0).then(|| list.row_at_index(at)).flatten();
        if row.is_none() && at >= 0 {
            return;
        }
        list.select_row(row.as_ref());
        let field = &parts.links.field;
        field.reset_relation(gtk::AccessibleRelation::ActiveDescendant);
        if let Some(row) = &row {
            let row: &gtk::Accessible = row.upcast_ref();
            field.update_relation(&[accessible::Relation::ActiveDescendant(row)]);
        }
        let name = items.borrow().get(at.max(0) as usize).map(Item::name);
        if let Some(name) = name.filter(|_| row.is_some()) {
            self.announce(&name);
        }
    }

    /// Finds work items for what is typed. One search runs at a time, always for the newest text.
    fn suggest(self: &Rc<Self>, parts: &Rc<Parts>) {
        let suggestions = &parts.links.suggestions;
        suggestions.list.unselect_all();
        if parts.links.wanted().is_none() {
            suggestions.show(Vec::new());
            self.show_empty_links(parts);
            return;
        }
        if suggestions.running.replace(true) {
            return;
        }
        let (app, parts) = (Rc::clone(self), Rc::clone(parts));
        glib::spawn_future_local(async move {
            let suggestions = &parts.links.suggestions;
            let own = parts.task_id();
            while let Some(text) = parts.links.wanted() {
                let (sent, places) = (text.clone(), suggestions.places.take());
                let find = move |bridge: &Bridge| find_items(bridge, &sent, places);
                // Without an answer there are no suggestions, and an id can still be typed.
                let found = app.core.read(find).await;
                let (mut items, places) = found.map(|(i, p)| (i, Some(p))).unwrap_or_default();
                suggestions.places.replace(places);
                if parts.links.wanted().as_ref() == Some(&text) {
                    items.retain(|item| item.task.id != own);
                    items.truncate(SUGGESTIONS);
                    suggestions.show(items);
                    app.show_empty_links(&parts);
                    break;
                }
            }
            suggestions.running.set(false);
        });
    }

    // Adding and removing

    fn submit_link(self: &Rc<Self>, parts: &Rc<Parts>, chosen: Option<Item>) {
        let Some(link) = typed_link(parts) else {
            parts.links.focus_field();
            return;
        };
        let chosen = chosen.or_else(|| parts.links.suggestions.selected());
        self.add_link(link, chosen);
    }

    /// Adds a link. What was typed for it stays in the field until it is stored.
    pub fn add_link(self: &Rc<Self>, link: TypedLink, chosen: Option<Item>) {
        let what = What::Link {
            typed: link.key(),
            chosen: chosen.as_ref().map(|item| item.task.id.clone()),
        };
        let Some(request) = self.request(&link.content, what) else {
            return;
        };
        let item = (request.name.clone(), link.sentence());
        let underway = self.underway(Some(item), SignAt::Task(request.task_id.clone()));
        let app = Rc::clone(self);
        glib::spawn_future_local(async move {
            let (id, relation) = (request.task_id.clone(), link.relation);
            let wanted = match chosen {
                Some(item) => Wanted::Task(item.task.id),
                None => Wanted::Typed(link.text.clone()),
            };
            let add = move |bridge: &Bridge| links::add(bridge, &id, relation, &wanted);
            let answer = underway.write("Linking", add).await;
            app.request_over(&request);
            if answer.is_ok() {
                app.forget_typed_link(&link);
            }
            if let Some(parts) = app.panel.open(&request.task_id)
                && parts.on_links()
                && parts.links.form.focus_child().is_some()
            {
                parts.links.focus_field();
            }
            match answer {
                Ok(done) => {
                    app.refreshed().await;
                    app.announce(&format!("{done} added"));
                }
                Err(err) => {
                    app.refresh();
                    app.not_done(&request, "linked", &format_bridge_error(&err));
                }
            }
        });
    }

    /// It is stored now, unless something else is typed there by now.
    fn forget_typed_link(&self, link: &TypedLink) {
        if let Some(parts) = self.panel.open(&link.content.task.id)
            && typed_link(&parts).is_some_and(|typed| typed.is_same(link))
        {
            parts.links.field.set_text("");
        }
        let mut kept = self.panel.typed_links.borrow_mut();
        kept.retain(|typed| !typed.is_same(link));
    }

    fn remove_link(self: &Rc<Self>, parts: &Parts, entry: &Entry) {
        let what = What::Unlink(entry.id.clone());
        let Some(request) = self.request(&parts.content.borrow(), what) else {
            return;
        };
        let name = format!("Remove: {} {}", entry.relation.label(), entry.name());
        let underway = self.underway(
            Some((request.name.clone(), name)),
            SignAt::Task(request.task_id.clone()),
        );
        let app = Rc::clone(self);
        let id = entry.id.clone();
        glib::spawn_future_local(async move {
            let remove = move |bridge: &Bridge| links::remove(bridge, &id);
            let answer = underway.write("Removing the link", remove).await;
            app.request_over(&request);
            match answer {
                Ok(()) => {
                    app.refreshed().await;
                    app.announce("Link removed");
                }
                Err(err) => app.not_done(&request, "unlinked", &format_bridge_error(&err)),
            }
        });
    }

    // Showing

    /// Shows the open task's links. If the data has changed since they were read, they are read now
    /// and shown again when they are there.
    pub fn update_links(self: &Rc<Self>, parts: &Rc<Parts>) {
        let page = &parts.links;
        let version = self.state.borrow().data_version;
        let read = page.read.borrow().clone();
        let current = matches!(&read, Some((read_at, _)) if *read_at == version);
        if !current && self.usable.get() == Some(true) && !page.reading.replace(true) {
            let (app, parts) = (Rc::clone(self), Rc::clone(parts));
            glib::spawn_future_local(async move { app.read_links(&parts, version).await });
        }
        let Some((_, entries)) = read else { return };
        self.show_blockers(parts, &entries);
        if parts.on_links() {
            self.show_links(parts, &entries);
        }
    }

    async fn read_links(self: &Rc<Self>, parts: &Rc<Parts>, version: u64) {
        let page = &parts.links;
        let sign = page.sign.clone();
        let waiting = Waiting::new("Reading the links", move |words| show_sign(&sign, words));
        let id = parts.task_id();
        let entries = self.core.read(move |bridge| links::read(bridge, &id)).await;
        drop(waiting);
        let failure = entries.as_ref().err().cloned();
        // A failure counts as read too, or it would be tried again at once. What was there stays.
        let entries = entries.map(Rc::new).or_else(|_| {
            let before = page.read.borrow().clone();
            before.map(|(_, entries)| entries).ok_or(())
        });
        page.read
            .replace(Some((version, entries.unwrap_or_default())));
        page.reading.set(false);
        let open = self.panel.parts();
        if open.is_some_and(|open| Rc::ptr_eq(&open, parts)) {
            if let Some(err) = failure {
                self.show_bridge_error(&err);
            }
            self.update_links(parts);
        }
    }

    fn show_blockers(self: &Rc<Self>, parts: &Rc<Parts>, entries: &[Entry]) {
        let blockers = &parts.blockers;
        let blocked = self.state.borrow().blocked.contains(&parts.task_id());
        let items: Vec<Item> = entries
            .iter()
            .filter_map(Entry::open_blocker)
            .filter(|_| blocked)
            .cloned()
            .collect();
        if *blockers.shown.borrow() == items {
            return;
        }
        let had_focus = blockers.root.focus_child().is_some();
        if had_focus {
            GtkWindowExt::set_focus(&self.window, None::<&gtk::Widget>);
        }
        widgets::clear(&blockers.list);
        for item in items.iter().take(BLOCKERS) {
            let row = hbox(0);
            row.set_accessible_role(gtk::AccessibleRole::ListItem);
            row.append(&self.item_button(parts, item));
            blockers.list.append(&row);
        }
        let more = items.len().saturating_sub(BLOCKERS);
        widgets::set_button_text(&blockers.more, &format!("Show {more} more in Links"));
        blockers.more.set_visible(more > 0);
        blockers.root.set_visible(!items.is_empty());
        blockers.shown.replace(items);
        if had_focus && !blockers.root.child_focus(gtk::DirectionType::TabForward) {
            parts.focus_tab();
        }
        parts.keep_cursor_in_view();
    }

    /// Opens a work item, also one of another project.
    fn item_button(self: &Rc<Self>, parts: &Rc<Parts>, item: &Item) -> gtk::Button {
        let button = gtk::Button::new();
        button.add_css_class("bb-link");
        button.set_hexpand(true);
        button.set_valign(gtk::Align::Center);
        button.set_child(Some(&item_line(item)));
        let mut name = item.name();
        if is_archived(item) {
            name.push_str(". Archived");
        }
        button.update_property(&[accessible::Property::Label(&name)]);
        button.set_tooltip_text(Some(&item.task.title));
        let (app, parts, item) = (Rc::clone(self), Rc::downgrade(parts), item.clone());
        button.connect_clicked(move |_| {
            if let Some(parts) = parts.upgrade()
                && !app.is_double_click()
            {
                app.open_linked(parts, item.clone());
            }
        });
        button
    }

    fn open_linked(self: &Rc<Self>, parts: Rc<Parts>, item: Item) {
        let app = Rc::clone(self);
        glib::spawn_future_local(async move {
            let looked = item.clone();
            let waiting = app.waiting_to_open(&item.id());
            let reason = app.core.read(move |b| looked.find_reason(b)).await;
            drop(waiting);
            if !app.panel.parts().is_some_and(|p| Rc::ptr_eq(&p, &parts)) {
                // The person has gone on with something else.
                return;
            }
            match reason {
                Ok(None) => app.go_to(&item).await,
                Ok(Some(reason)) => {
                    app.refresh();
                    app.set_error(reason);
                }
                Err(err) => app.show_bridge_error(&err),
            }
        });
    }

    fn show_empty_links(&self, parts: &Parts) {
        let page = &parts.links;
        let empty = matches!(&*page.read.borrow(), Some((_, entries)) if entries.is_empty());
        let suggesting = page.suggestions.root.is_visible();
        page.nothing.set_visible(empty && !suggesting);
    }

    /// A link that has a row already keeps it, unless it looks different now.
    fn show_links(self: &Rc<Self>, parts: &Rc<Parts>, entries: &[Entry]) {
        self.show_empty_links(parts);
        let page = &parts.links;
        let mut before = page.rows.take();
        if before.iter().map(|row| &row.entry).eq(entries) {
            page.rows.replace(before);
            return;
        }
        let focus = before
            .iter()
            .position(|row| row.root.focus_child().is_some())
            .map(|at| (at, before[at].entry.id.clone()));
        let on_open = |row: &Row| row.open.as_ref().is_some_and(|open| open.has_focus());
        let on_open = focus.as_ref().is_some_and(|(at, _)| on_open(&before[*at]));
        let stays = |row: &Row| entries.contains(&row.entry);
        if focus.as_ref().is_some_and(|(at, _)| !stays(&before[*at])) {
            // Otherwise GTK looks for another place for it after the frame.
            GtkWindowExt::set_focus(&self.window, None::<&gtk::Widget>);
        }
        for row in before.extract_if(.., |row| !stays(row)) {
            if let Some(list) = row.root.parent().and_downcast::<gtk::Box>() {
                list.remove(&row.root);
            }
        }
        let mut rows = Vec::with_capacity(entries.len());
        for (relation, group) in Relation::ALL.iter().zip(&page.groups) {
            let mut above = None;
            for entry in entries.iter().filter(|each| each.relation == *relation) {
                let known = before.iter().position(|row| row.entry == *entry);
                let row = match known {
                    Some(at) => before.remove(at),
                    None => self.link_row(parts, entry),
                };
                let root = row.root.clone().upcast();
                widgets::place_after(&group.list, &root, above.as_ref());
                above = Some(root);
                rows.push(row);
            }
            group.root.set_visible(above.is_some());
        }
        if let Some((at, id)) = focus {
            let same = rows.iter().find(|row| row.entry.id == id);
            match same.or(rows.get(at)).or(rows.last()) {
                Some(row) if row.root.focus_child().is_some() => (),
                Some(row) => {
                    let open = row.open.as_ref().filter(|_| on_open);
                    open.unwrap_or(&row.remove).grab_focus();
                }
                None => page.focus_field(),
            }
        }
        page.rows.replace(rows);
    }

    fn link_row(self: &Rc<Self>, parts: &Rc<Parts>, entry: &Entry) -> Row {
        let root = gtk::Box::builder()
            .spacing(6)
            .accessible_role(gtk::AccessibleRole::ListItem)
            .build();
        root.add_css_class("bb-link-row");
        let (open, remove) = match &entry.end {
            End::Item(item) => {
                let open = self.item_button(parts, item);
                root.append(&open);
                (Some(open), format!("Remove link to {}", entry.name()))
            }
            End::Text(text) => {
                self.fill_evidence(&root, text);
                (None, format!("Remove evidence {}", entry.name()))
            }
        };
        let remove = widgets::icon_button(Icon::Close, &remove);
        root.append(&remove);
        let (app, weak, removed) = (Rc::clone(self), Rc::downgrade(parts), entry.clone());
        remove.connect_clicked(move |_| {
            if let Some(parts) = weak.upgrade()
                && !app.is_double_click()
            {
                app.remove_link(&parts, &removed);
            }
        });
        Row {
            entry: entry.clone(),
            root,
            open,
            remove,
        }
    }

    /// The text can come from any program. It is only ever shown as text, and only a plain web
    /// address can be opened.
    fn fill_evidence(self: &Rc<Self>, row: &gtk::Box, text: &str) {
        row.append(&icons::icon(Icon::Link));
        let line = label(&shown(text, 300), "bb-link-title");
        line.set_single_line_mode(true);
        line.set_hexpand(true);
        line.set_tooltip_text(Some(&shown(text, 1000)));
        row.append(&line);
        let brief = shown(text, 60);
        if let Some(host) = web_host(text) {
            let open = widgets::text_button("Open", "bb-secondary");
            let name = format!("Open {host} in the web browser");
            icons::name_control(&open, &name);
            let (app, address) = (Rc::clone(self), text.to_string());
            open.connect_clicked(move |_| {
                if !app.is_double_click() {
                    app.open_in_browser(&address);
                }
            });
            row.append(&open);
        }
        let copy = widgets::text_button("Copy", "bb-secondary");
        copy.update_property(&[accessible::Property::Label(&format!("Copy {brief}"))]);
        let (app, text) = (Rc::clone(self), text.to_string());
        copy.connect_clicked(move |_| {
            app.window.clipboard().set_text(&text);
            app.announce("Copied");
        });
        row.append(&copy);
    }

    fn open_in_browser(self: &Rc<Self>, address: &str) {
        let app = Rc::clone(self);
        let opened = move |answer: Result<(), glib::Error>| {
            if let Err(err) = answer {
                app.set_error(format!("The link could not be opened. {}", err.message()));
            }
        };
        let launcher = gtk::UriLauncher::new(address);
        launcher.launch(Some(&self.window), None::<&gio::Cancellable>, opened);
    }
}

fn typed_link(parts: &Parts) -> Option<TypedLink> {
    let text = parts.links.field.text();
    (!text.trim().is_empty()).then(|| TypedLink {
        content: parts.content.borrow().clone(),
        relation: parts.links.relation(),
        text: text.to_string(),
    })
}
