//! The search window: work items and projects from all projects, or a way to switch between projects
//! while nothing is typed.
//!
//! It is a layer over the page, not a window of its own, so a click beside it closes it on every
//! desktop. The reading thread searches. One search runs at a time and always for the newest text; an
//! answer for a text that is no longer in the field is thrown away.

use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::time::Duration;

use gtk::prelude::*;
use gtk::{accessible, gdk, glib};
use gtk4 as gtk;

use crate::bridge::{Bridge, BridgeError, Lane, Project, Task, TaskStatus};
use crate::draft::Gone;
use crate::icons;
use crate::state::{display_task_id, format_bridge_error, is_task_done};
use crate::ui::App;
use crate::waiting::{Waiting, show_sign};
use crate::widgets::{self, hbox, label, vbox};

/// As many work items as OpenBoard shows on macOS.
const MOST_TASKS: u32 = 40;
/// The number of results is read out once the person has stopped typing.
const TYPED: Duration = Duration::from_millis(700);

/// A work item and where it is.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Item {
    pub task: Box<Task>,
    pub project: Project,
    pub lane: Option<Lane>,
}

impl Item {
    /// `OB-7`
    pub fn id(&self) -> String {
        display_task_id(&self.project.key, self.task.number)
    }

    /// The name of its lane, or its status if the lane is not known.
    pub fn place(&self) -> &str {
        let lane = self.lane.as_ref();
        lane.map_or(self.task.status.label(), |lane| lane.name.as_str())
    }

    pub fn status(&self) -> TaskStatus {
        let lane = self.lane.as_ref();
        lane.map_or(self.task.status, |lane| lane.status)
    }

    /// The accessible name.
    pub fn name(&self) -> String {
        format!(
            "{}, {}: {}. Project {}. {}",
            self.id(),
            self.task.kind.label(),
            self.task.title,
            self.project.name,
            self.place()
        )
    }

    /// Why it can't be opened any more.
    pub fn find_reason(&self, bridge: &Bridge) -> Result<Option<String>, BridgeError> {
        let Self { task, project, .. } = self;
        let gone = Gone::find(bridge, &task.id, &project.id, &project.name)?;
        Ok(gone.map(|gone| why_gone(&gone, &task.title)))
    }
}

fn why_gone(gone: &Gone, title: &str) -> String {
    match gone {
        Gone::Archived => format!("“{title}” was archived."),
        Gone::Deleted => format!("“{title}” was deleted."),
        Gone::ProjectArchived(name) => format!("The project “{name}” was archived."),
        Gone::ProjectDeleted(name) => format!("The project “{name}” was deleted."),
    }
}

/// One row.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Hit {
    Project(Project),
    Task(Item),
}

impl Hit {
    fn id(&self) -> &str {
        match self {
            Self::Project(project) => &project.id,
            Self::Task(item) => &item.task.id,
        }
    }

    fn is_same(&self, other: &Self) -> bool {
        matches!(self, Self::Project(_)) == matches!(other, Self::Project(_))
            && self.id() == other.id()
    }

    #[cfg(test)]
    fn title(&self) -> &str {
        match self {
            Self::Project(project) => &project.name,
            Self::Task(item) => &item.task.title,
        }
    }

    /// The accessible name.
    fn name(&self) -> String {
        match self {
            Self::Project(project) => format!("Project {}, {}", project.name, project.key),
            Self::Task(item) => item.name(),
        }
    }

    /// Why it can't be opened any more.
    fn find_reason(&self, bridge: &Bridge) -> Result<Option<String>, BridgeError> {
        let project = match self {
            Self::Task(item) => return item.find_reason(bridge),
            Self::Project(project) => project,
        };
        let projects = bridge.projects(true)?;
        let gone = match projects.iter().find(|each| each.id == project.id) {
            None => Gone::ProjectDeleted(project.name.clone()),
            Some(now) if now.archived => Gone::ProjectArchived(project.name.clone()),
            Some(_) => return Ok(None),
        };
        Ok(Some(why_gone(&gone, &project.name)))
    }
}

/// The projects and their lanes as they were in one version of the data, kept for the next search.
#[derive(Debug, Default)]
pub struct Places {
    version: u64,
    projects: Vec<Project>,
    lanes: Vec<Lane>,
}

impl Places {
    fn read(bridge: &Bridge, version: u64) -> Result<Self, BridgeError> {
        let projects = bridge.projects(false)?;
        let mut lanes = Vec::new();
        for project in &projects {
            lanes.extend(bridge.lanes(&project.id)?);
        }
        Ok(Self {
            version,
            projects,
            lanes,
        })
    }
}

#[derive(Debug)]
struct Found {
    hits: Vec<Hit>,
    places: Places,
}

impl Found {
    /// The results for `text`. `places` are from an earlier search.
    fn read(bridge: &Bridge, text: &str, mut places: Option<Places>) -> Result<Self, BridgeError> {
        let mut tries = 0;
        loop {
            // Read first: a later commit makes this result old, and the next look at the file notices.
            let version = bridge.data_version()?;
            let known = places.take().filter(|places| places.version == version);
            let places = match known {
                Some(places) => places,
                None => Places::read(bridge, version)?,
            };
            let hits = Self::hits(bridge, text, &places)?;
            tries += 1;
            // If another program committed in between, a result and its project may not fit together.
            if tries == 3 || bridge.data_version()? == version {
                return Ok(Self { hits, places });
            }
        }
    }

    fn hits(bridge: &Bridge, text: &str, places: &Places) -> Result<Vec<Hit>, BridgeError> {
        if text.trim().is_empty() {
            return Ok(places.projects.iter().cloned().map(Hit::Project).collect());
        }
        let found = bridge.search(text, MOST_TASKS)?;
        let tasks = found.tasks.into_iter().filter_map(|task| {
            let project = places.projects.iter().find(|p| p.id == task.project_id)?;
            let lane = places.lanes.iter().find(|lane| lane.id == task.lane_id);
            Some(Hit::Task(Item {
                project: project.clone(),
                lane: lane.cloned(),
                task: Box::new(task),
            }))
        });
        let projects = found.projects.into_iter().map(Hit::Project);
        Ok(projects.chain(tasks).collect())
    }
}

/// The work items for `text`, best first, and the places for the next search.
pub fn find_items(
    bridge: &Bridge,
    text: &str,
    places: Option<Places>,
) -> Result<(Vec<Item>, Places), BridgeError> {
    let found = Found::read(bridge, text, places)?;
    let items = found.hits.into_iter().filter_map(|hit| match hit {
        Hit::Task(item) => Some(item),
        Hit::Project(_) => None,
    });
    Ok((items.collect(), found.places))
}

/// The row to select in `now`: the one that was selected in `before`, or the one in its place, if the
/// person chose it or only the data has changed. Otherwise the first.
fn selection(before: &[Hit], at: usize, now: &[Hit], keep: bool, same_text: bool) -> usize {
    let same = before
        .get(at)
        .and_then(|hit| now.iter().position(|each| each.is_same(hit)));
    match same {
        Some(same) if keep || same_text => same,
        None if same_text => at.min(now.len().saturating_sub(1)),
        _ => 0,
    }
}

/// What the line under the field is about.
#[derive(Clone, Copy, Default, PartialEq)]
enum Words {
    /// The results. The next answer replaces it.
    #[default]
    Answer,
    /// A result that could not be opened. It stays until something else is typed.
    Reason,
    /// The data can't be read.
    Error,
}

pub struct Search {
    /// Covers the whole window.
    pub root: gtk::Box,
    card: gtk::Box,
    field: gtk::Entry,
    scroll: gtk::ScrolledWindow,
    list: gtk::ListBox,
    /// Why there are no results, or why one could not be opened.
    message: gtk::Label,
    words: Cell<Words>,
    sign: gtk::Label,
    /// What the list shows.
    hits: Rc<RefCell<Vec<Hit>>>,
    /// The text that `hits` belong to. `None` before the first answer and after an error.
    text: RefCell<Option<String>>,
    places: RefCell<Option<Places>>,
    /// The version of the data that the last answer was read from.
    version: Cell<Option<u64>>,
    running: Cell<bool>,
    /// Whether the person has moved the selection since the text changed.
    moved: Cell<bool>,
    /// Return was pressed before the answer was there.
    open_first: Cell<bool>,
    /// Set while a result is being opened.
    opening: Cell<bool>,
    count: Cell<Option<glib::SourceId>>,
    focus_before: RefCell<Option<glib::WeakRef<gtk::Widget>>>,
}

impl Search {
    pub fn new() -> Self {
        let card = vbox(0);
        card.add_css_class("bb-search");
        card.set_halign(gtk::Align::Center);
        card.set_valign(gtk::Align::Start);
        // `root` takes all the room, also where the card is too narrow for it.
        card.set_hexpand(true);
        let field = widgets::entry("Search work items and projects", "Search");
        // The width of the card, about 600 pixels. It gets narrower in a narrow window.
        field.set_max_width_chars(55);
        card.append(&field);
        let message = widgets::paragraph("", "bb-search-message");
        message.set_max_width_chars(20);
        message.set_visible(false);
        card.append(&message);

        let list = gtk::ListBox::new();
        list.set_selection_mode(gtk::SelectionMode::Browse);
        list.update_property(&[accessible::Property::Label("Results")]);
        let scroll = gtk::ScrolledWindow::builder()
            .hscrollbar_policy(gtk::PolicyType::Never)
            .propagate_natural_height(true)
            .max_content_height(456)
            .child(&list)
            .build();
        card.append(&scroll);
        let sign = widgets::sign();
        card.append(&sign);

        let root = gtk::Box::builder()
            .accessible_role(gtk::AccessibleRole::Dialog)
            .visible(false)
            .build();
        root.update_property(&[
            accessible::Property::Label("Search"),
            accessible::Property::Modal(true),
        ]);
        root.add_css_class("bb-behind-search");
        root.append(&card);

        let hits: Rc<RefCell<Vec<Hit>>> = Rc::default();
        let shown = Rc::clone(&hits);
        list.set_header_func(move |row, above| {
            let hits = shown.borrow();
            let heading = |row: &gtk::ListBoxRow| match hits.get(row.index() as usize) {
                Some(Hit::Project(_)) => "Projects",
                _ => "Work items",
            };
            let own = heading(row);
            let header = (above.map(heading) != Some(own)).then(|| label(own, "bb-section"));
            row.set_header(header.as_ref());
        });
        Self {
            root,
            card,
            field,
            scroll,
            list,
            message,
            words: Cell::default(),
            sign,
            hits,
            text: RefCell::default(),
            places: RefCell::default(),
            version: Cell::default(),
            running: Cell::default(),
            moved: Cell::default(),
            open_first: Cell::default(),
            opening: Cell::default(),
            count: Cell::default(),
            focus_before: RefCell::default(),
        }
    }

    pub fn is_open(&self) -> bool {
        self.root.is_visible()
    }

    fn typed(&self) -> String {
        self.field.text().to_string()
    }

    /// Whether the rows are the answer to the text in the field.
    fn is_answered(&self) -> bool {
        self.text.borrow().as_ref() == Some(&self.typed())
    }

    fn selected(&self) -> usize {
        let row = self.list.selected_row();
        row.map_or(0, |row| row.index().max(0) as usize)
    }

    fn select(&self, at: usize) {
        let row = self.list.row_at_index(at as i32);
        self.list.select_row(row.as_ref());
        self.field
            .reset_relation(gtk::AccessibleRelation::ActiveDescendant);
        if let Some(row) = &row {
            let row: &gtk::Accessible = row.upcast_ref();
            self.field
                .update_relation(&[accessible::Relation::ActiveDescendant(row)]);
        }
    }

    /// Changes the rows, if they are others than before.
    fn show(&self, hits: Vec<Hit>, selected: usize) {
        if *self.hits.borrow() != hits {
            self.list.remove_all();
            let rows: Vec<gtk::ListBoxRow> = hits.iter().map(result_row).collect();
            self.hits.replace(hits);
            for row in &rows {
                self.list.append(row);
            }
            // The rows have no places before the next frame.
            let first_frame = Cell::new(true);
            let list = self.list.clone();
            self.scroll.add_tick_callback(move |scroll, _| {
                if first_frame.replace(false) {
                    return glib::ControlFlow::Continue;
                }
                reveal_selected(scroll, &list);
                glib::ControlFlow::Break
            });
        }
        self.scroll.set_visible(!self.hits.borrow().is_empty());
        self.select(selected);
    }

    fn say(&self, message: &str, words: Words) {
        show_sign(&self.message, message);
        self.words.set(words);
        self.message.set_css_classes(match words {
            Words::Answer => &["bb-search-message"],
            Words::Reason => &["bb-search-message", "bb-search-reason"],
            Words::Error => &["bb-search-message", "bb-search-error"],
        });
    }
}

/// Scrolls to the selected row.
fn reveal_selected(scroll: &gtk::ScrolledWindow, list: &gtk::ListBox) {
    let at = scroll.vadjustment();
    let Some(row) = list.selected_row().filter(|row| row.index() > 0) else {
        return at.set_value(0.0);
    };
    if let Some(bounds) = row.compute_bounds(list) {
        let top = f64::from(bounds.y());
        at.clamp_page(top, top + f64::from(bounds.height()));
    }
}

fn result_row(hit: &Hit) -> gtk::ListBoxRow {
    let line = hbox(12);
    line.add_css_class("bb-result");
    let picture = |picture: gtk::Widget| {
        let place = hbox(0);
        place.set_size_request(23, -1);
        // Otherwise it would grow because of the picture.
        place.set_hexpand(false);
        place.set_valign(gtk::Align::Center);
        picture.set_hexpand(true);
        picture.set_halign(gtk::Align::Center);
        place.append(&picture);
        line.append(&place);
    };
    match hit {
        Hit::Project(project) => {
            picture(widgets::project_mark(project, 16));
            let name = label(&project.name, "bb-result-title");
            name.set_hexpand(true);
            line.append(&name);
            line.append(&whole(&project.key));
        }
        Hit::Task(item) => {
            let Item { task, project, .. } = item;
            picture(icons::kind(task.kind).upcast());
            let text = vbox(2);
            text.set_hexpand(true);
            let title = label(&task.title, "bb-result-title");
            if is_task_done(task) {
                title.add_css_class("bb-result-done");
            }
            text.append(&title);
            let about = hbox(10);
            about.append(&whole(&item.id()));
            about.append(&label(&project.name, "bb-result-about"));
            let place = hbox(5);
            place.append(&icons::status(item.status()));
            place.append(&label(item.place(), "bb-result-about"));
            about.append(&place);
            text.append(&about);
            line.append(&text);
        }
    }
    let row = gtk::ListBoxRow::new();
    // The keyboard focus stays in the field.
    row.set_focusable(false);
    row.set_child(Some(&line));
    row.update_property(&[accessible::Property::Label(&hit.name())]);
    row
}

/// An id or a key, which is never cut.
pub fn whole(text: &str) -> gtk::Label {
    let label = label(text, "bb-id");
    label.set_ellipsize(gtk::pango::EllipsizeMode::None);
    label
}

pub fn is_search_key(key: gdk::Key, held: gdk::ModifierType) -> bool {
    let held = held & gtk::accelerator_get_default_mod_mask();
    held == gdk::ModifierType::CONTROL_MASK && key == gdk::Key::k
}

impl App {
    pub fn connect_search(self: &Rc<Self>) {
        let search = &self.search;
        let app = Rc::clone(self);
        search.field.connect_changed(move |_| {
            let search = &app.search;
            search.open_first.set(false);
            search.moved.set(false);
            app.search_now();
        });
        let app = Rc::clone(self);
        search.field.connect_activate(move |_| {
            if app.search.is_answered() {
                app.open_result(app.search.selected());
            } else {
                app.search.open_first.set(true);
                app.search_now();
            }
        });
        let app = Rc::clone(self);
        search
            .list
            .connect_row_activated(move |_, row| app.open_result(row.index() as usize));

        let keys = gtk::EventControllerKey::new();
        let app = Rc::clone(self);
        keys.connect_key_pressed(move |_, key, _, _| {
            match key {
                gdk::Key::Escape => app.close_search(),
                gdk::Key::Down | gdk::Key::KP_Down => app.move_selection(1),
                gdk::Key::Up | gdk::Key::KP_Up => app.move_selection(-1),
                // There is nothing else to go to.
                gdk::Key::Tab | gdk::Key::ISO_Left_Tab => (),
                _ => return glib::Propagation::Proceed,
            }
            glib::Propagation::Stop
        });
        search.root.add_controller(keys);

        let clicks = gtk::GestureClick::new();
        let app = Rc::clone(self);
        clicks.connect_pressed(move |clicks, _, x, y| {
            let search = &app.search;
            let point = gtk::graphene::Point::new(x as f32, y as f32);
            let card = search.card.compute_bounds(&search.root);
            if !card.is_some_and(|card| card.contains_point(&point)) {
                clicks.set_state(gtk::EventSequenceState::Claimed);
                app.close_search();
            }
        });
        search.root.add_controller(clicks);
        self.search_from_popovers();
    }

    /// The keys pressed in an open menu or form don't reach the window, so each gets its own Ctrl K.
    fn search_from_popovers(self: &Rc<Self>) {
        let app = Rc::clone(self);
        let current: RefCell<Option<(gtk::Widget, gtk::EventController)>> = RefCell::default();
        self.window.connect_focus_widget_notify(move |window| {
            let popover = GtkWindowExt::focus(window)
                .and_then(|focus| focus.ancestor(gtk::Popover::static_type()));
            if current.borrow().as_ref().map(|(at, _)| at) == popover.as_ref() {
                return;
            }
            if let Some((before, keys)) = current.take() {
                before.remove_controller(&keys);
            }
            let Some(popover) = popover else { return };
            let keys = gtk::EventControllerKey::new();
            keys.set_propagation_phase(gtk::PropagationPhase::Capture);
            let app = Rc::clone(&app);
            keys.connect_key_pressed(move |_, key, _, held| {
                if !is_search_key(key, held) {
                    return glib::Propagation::Proceed;
                }
                // Not while the popover handles the key: it closes, and this controller goes.
                let app = Rc::clone(&app);
                glib::idle_add_local_once(move || app.open_search());
                glib::Propagation::Stop
            });
            popover.add_controller(keys.clone());
            current.replace(Some((popover, keys.upcast())));
        });
    }

    /// Opens the search window. If it is open, its text is selected, ready to be replaced.
    pub fn open_search(self: &Rc<Self>) {
        let search = &self.search;
        if search.is_open() {
            search.field.grab_focus();
            return;
        }
        if self.closing.get() {
            return;
        }
        // An open menu or form gives way. What was typed into it stays there.
        let mut before = GtkWindowExt::focus(&self.window);
        while let Some(popover) = before
            .as_ref()
            .and_then(|focus| focus.ancestor(gtk::Popover::static_type()))
            .and_downcast::<gtk::Popover>()
        {
            before = popover.parent();
            popover.popdown();
        }
        search
            .focus_before
            .replace(before.map(|widget| widget.downgrade()));
        // Whatever goes on there, the page does not take the focus.
        search.root.set_visible(true);
        search.field.grab_focus();
        self.under_search.set_can_focus(false);
        search.version.set(None);
        search.text.replace(None);
        search.hits.replace(Vec::new());
        search.list.remove_all();
        search.scroll.set_visible(false);
        search.say("", Words::Answer);
        if search.typed().is_empty() {
            search.moved.set(false);
            self.search_now();
        } else {
            search.field.set_text("");
        }
    }

    /// Closes the search window and gives the focus back.
    pub fn close_search(&self) {
        if !self.search.is_open() {
            return;
        }
        self.hide_search();
        let before = self.search.focus_before.take();
        let Some(before) = before.and_then(|before| before.upgrade()) else {
            return;
        };
        // Nothing scrolls: the page looks as it did before.
        self.focus_in_place(&before);
    }

    fn hide_search(&self) {
        let search = &self.search;
        search.open_first.set(false);
        search.opening.set(false);
        if let Some(count) = search.count.take() {
            count.remove();
        }
        self.under_search.set_can_focus(true);
        GtkWindowExt::set_focus(&self.window, None::<&gtk::Widget>);
        search.root.set_visible(false);
    }

    fn move_selection(&self, step: i32) {
        let search = &self.search;
        let at = search.selected() as i32 + step;
        if at < 0 || at >= search.hits.borrow().len() as i32 {
            return;
        }
        search.moved.set(true);
        search.select(at as usize);
        reveal_selected(&search.scroll, &search.list);
        // The focus stays in the field, so a screen reader would say nothing.
        let name = search.hits.borrow().get(at as usize).map(Hit::name);
        self.announce(&name.unwrap_or_default());
    }

    /// Searches for the text in the field, now or when the search that is running is over.
    pub fn search_now(self: &Rc<Self>) {
        let search = &self.search;
        if !search.is_open() {
            return;
        }
        if self.usable.get() == Some(false) {
            let known = self.state.borrow().error.clone();
            let message = known.unwrap_or_else(|| "The data file could not be opened.".to_string());
            return search.say(&message, Words::Error);
        }
        if search.typed().trim().is_empty() && !search.is_answered() {
            // These are known already.
            let projects = self.state.borrow().projects.clone();
            if !projects.is_empty() {
                let projects = projects.into_iter().map(Hit::Project).collect();
                search.show(projects, 0);
                search.text.replace(Some(search.typed()));
            }
        }
        if search.running.replace(true) {
            return;
        }
        let app = Rc::clone(self);
        glib::spawn_future_local(async move {
            let search = &app.search;
            let sign = search.sign.clone();
            let waiting = Waiting::new("Searching", move |words| show_sign(&sign, words));
            while search.is_open() {
                let text = search.typed();
                let places = search.places.take();
                let sent = text.clone();
                let find = move |bridge: &Bridge| Found::read(bridge, &sent, places);
                let found = app.core.read(find).await;
                if search.is_open() && search.typed() == text {
                    app.show_found(text, found);
                    break;
                }
                if let Ok(found) = found {
                    search.places.replace(Some(found.places));
                }
            }
            drop(waiting);
            search.running.set(false);
        });
    }

    fn show_found(self: &Rc<Self>, text: String, found: Result<Found, BridgeError>) {
        let search = &self.search;
        let open_first = search.open_first.take();
        let Found { hits, places } = match found {
            Ok(found) => found,
            Err(err) => {
                let message = format_bridge_error(&err);
                if search.message.text() != message {
                    self.announce(&message);
                }
                search.show(Vec::new(), 0);
                search.say(&message, Words::Error);
                search.text.replace(None);
                search.version.set(None);
                return;
            }
        };
        search.version.set(Some(places.version));
        search.places.replace(Some(places));
        let same_text = search.text.borrow().as_ref() == Some(&text);
        let changed = !same_text || *search.hits.borrow() != hits;
        let at = selection(
            &search.hits.borrow(),
            search.selected(),
            &hits,
            search.moved.get(),
            same_text,
        );
        if !same_text || search.words.get() != Words::Reason {
            let message = match text.trim() {
                _ if !hits.is_empty() => String::new(),
                "" => "There are no projects yet.".to_string(),
                text => format!("Nothing found for “{text}”."),
            };
            search.say(&message, Words::Answer);
        }
        search.show(hits, at);
        search.text.replace(Some(text));
        if open_first {
            self.open_result(at);
        } else if changed {
            self.announce_count();
        }
    }

    /// Says how many results there are, once nothing has changed for a moment.
    fn announce_count(self: &Rc<Self>) {
        let app = Rc::clone(self);
        let say = glib::timeout_add_local_once(TYPED, move || {
            let search = &app.search;
            search.count.take();
            if !search.is_answered() {
                return;
            }
            let words = match search.hits.borrow().len() {
                0 => search.message.text().to_string(),
                1 => "1 result".to_string(),
                more => format!("{more} results"),
            };
            app.announce(&words);
        });
        if let Some(earlier) = self.search.count.replace(Some(say)) {
            earlier.remove();
        }
    }

    /// Whether the results may be older than this version of the data.
    pub fn is_search_older_than(&self, version: u64) -> bool {
        self.search.is_open()
            && !self.search.running.get()
            && self.search.version.get() != Some(version)
    }

    /// Opens a result, or says why that is no longer possible.
    fn open_result(self: &Rc<Self>, at: usize) {
        let search = &self.search;
        let Some(hit) = search.hits.borrow().get(at).cloned() else {
            return;
        };
        if search.opening.replace(true) {
            return;
        }
        let app = Rc::clone(self);
        glib::spawn_future_local(async move {
            let search = &app.search;
            let text = search.typed();
            let (looked, sign) = (hit.clone(), search.sign.clone());
            let waiting = Waiting::new("Opening", move |words| show_sign(&sign, words));
            let reason = app.core.read(move |b| looked.find_reason(b)).await;
            drop(waiting);
            if !search.opening.replace(false) || !search.is_open() || search.typed() != text {
                // The person has gone on with something else.
                return;
            }
            let message = match reason {
                Ok(None) => {
                    app.hide_search();
                    return match &hit {
                        Hit::Project(project) => app.go_to_project(&project.id).await,
                        Hit::Task(item) => app.go_to(item).await,
                    };
                }
                Ok(Some(reason)) => reason,
                Err(err) => format_bridge_error(&err),
            };
            app.search_now();
            search.say(&message, Words::Reason);
            app.announce(&message);
        });
    }

    /// Whether this project's board is shown and stays.
    fn is_at(&self, project_id: &str) -> bool {
        self.state.borrow().selected_project_id.as_deref() == Some(project_id)
            && self.watch.wants_no_project()
    }

    async fn go_to_project(self: &Rc<Self>, id: &str) {
        if !self.is_at(id) {
            self.read_project(id).await;
        }
        if self.is_at(id) {
            self.reveal_in_switcher();
        }
    }

    async fn read_project(self: &Rc<Self>, id: &str) {
        self.open_project(id);
        for _ in 0..3 {
            self.refreshed().await;
            // Other programs may keep it from being read by writing all the time.
            if self.watch.wants_no_project() {
                break;
            }
        }
    }

    /// Opens a work item on its board and shows its card.
    pub async fn go_to(self: &Rc<Self>, item: &Item) {
        let Item { task, project, .. } = item;
        let has_task = |app: &Self| {
            let state = app.state.borrow();
            state.tasks.iter().any(|each| each.id == task.id)
        };
        if !self.is_at(&project.id) || !has_task(self) {
            self.read_project(&project.id).await;
        }
        if !self.is_at(&project.id) {
            // It could not be read, which the window says, or another project was chosen meanwhile.
            return;
        }
        self.reveal_in_switcher();
        if !has_task(self) {
            if self.state.borrow().error.is_none() {
                self.set_error(format!("“{}” is no longer on the board.", task.title));
            }
            return;
        }
        self.open_task(&task.id);
        self.show_card(&task.id);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn titles(hits: &[Hit]) -> Vec<&str> {
        hits.iter().map(Hit::title).collect()
    }

    #[test]
    fn results_carry_their_project_and_lane() {
        let bridge = Bridge::open("").unwrap();
        let web = bridge.create_project("Website", None).unwrap();
        let book = bridge.create_project("Book", None).unwrap();
        let lanes = bridge.lanes(&web.id).unwrap();
        let header = bridge
            .create_task(&lanes[2].id, "Book the header", true)
            .unwrap();

        let found = Found::read(&bridge, " ", None).unwrap();
        assert_eq!(titles(&found.hits), ["Website", "Book"]);
        let places = found.places;
        let found = Found::read(&bridge, "book", Some(places)).unwrap();
        assert_eq!(titles(&found.hits), ["Book", "Book the header"]);
        assert_eq!(
            found.hits[1].name(),
            "WEB-1, Task: Book the header. Project Website. In Progress"
        );
        assert_eq!(found.hits[0].name(), "Project Book, BOO");

        // What is kept from an earlier search is not used for other data.
        bridge.move_task(&header.id, &lanes[3].id, 0).unwrap();
        let found = Found::read(&bridge, "header", Some(found.places)).unwrap();
        assert!(found.hits[0].name().ends_with("Done"));
        assert_eq!(found.places.version, bridge.data_version().unwrap());

        assert_eq!(found.hits[0].find_reason(&bridge).unwrap(), None);
        bridge.archive_task(&header.id).unwrap();
        assert_eq!(
            found.hits[0].find_reason(&bridge).unwrap().unwrap(),
            "“Book the header” was archived."
        );
        let gone = Hit::Project(Project {
            id: "nowhere".into(),
            ..book
        });
        assert_eq!(
            gone.find_reason(&bridge).unwrap().unwrap(),
            "The project “Book” was deleted."
        );
    }

    #[test]
    fn the_selection_stays_on_its_item_when_the_data_changes() {
        let bridge = Bridge::open("").unwrap();
        for name in ["A", "B", "C", "D"] {
            bridge.create_project(name, None).unwrap();
        }
        let all = Found::read(&bridge, "", None).unwrap().hits;
        let without = |names: &[&str]| -> Vec<Hit> {
            let left = all.iter().filter(|hit| !names.contains(&hit.title()));
            left.cloned().collect()
        };
        assert_eq!(selection(&all, 2, &without(&["A"]), false, true), 1);
        // It is gone, and the next one is in its place.
        assert_eq!(selection(&all, 2, &without(&["C"]), true, true), 2);
        assert_eq!(selection(&all, 3, &without(&["D"]), true, true), 2);
        assert_eq!(selection(&all, 3, &[], true, true), 0);
        // Other text: the best match, unless the person has chosen one that is still there.
        assert_eq!(selection(&all, 2, &without(&["A"]), false, false), 0);
        assert_eq!(selection(&all, 2, &without(&["A"]), true, false), 1);
        assert_eq!(selection(&all, 2, &without(&["C"]), true, false), 0);
    }
}
