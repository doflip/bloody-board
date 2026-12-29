//! The board: the toolbar, the lanes with their cards, and the forms for new work items.

use std::cell::{Cell, RefCell};
use std::collections::{HashMap, HashSet};
use std::rc::Rc;

use gtk::prelude::*;
use gtk::{accessible, gdk, glib};
use gtk4 as gtk;

use crate::bridge::{Bridge, Lane, Task, TaskStatus};
use crate::icons::{self, Icon};
use crate::state::{BoardState, CardView};
use crate::ui::App;
use crate::waiting::SignAt;
use crate::widgets::{self, Anchor, hbox, label, spacer, vbox};

const LANE_WIDTH: i32 = 303;
/// The height of the fade at the foot of a lane that goes on below.
const FADE: i32 = 34;

pub struct Board {
    pub toolbar: gtk::Box,
    count: gtk::Label,
    form: TaskForm,
    /// The lanes side by side, scrolled sideways.
    pub scroll: gtk::ScrolledWindow,
    lanes: gtk::Box,
    /// The project whose lanes are shown.
    project_id: RefCell<Option<String>>,
    columns: RefCell<Vec<Column>>,
    /// The cards by the id of their task.
    cards: RefCell<HashMap<String, Card>>,
    composer: Composer,
    /// Work items that could not be created and whose titles are in no form any more.
    pub unsent: RefCell<Vec<NewTask>>,
    /// Set while a refresh gives the keyboard focus back, which must not scroll anything.
    keep_place: Cell<bool>,
}

struct Column {
    lane_id: String,
    root: gtk::Box,
    /// The name and status that the head shows.
    shown: RefCell<Option<(String, TaskStatus)>>,
    ring: gtk::Box,
    name: gtk::Label,
    count: gtk::Label,
    /// The tasks whose cards are in the list, from top to bottom.
    tasks: RefCell<Vec<String>>,
    list: gtk::Box,
    /// Opens the composer at the top.
    add: gtk::Button,
    /// Opens it at the end.
    new_task: gtk::Button,
    scroll: gtk::ScrolledWindow,
}

struct Card {
    button: gtk::Button,
    face: gtk::Box,
    kind: gtk::Box,
    id: gtk::Label,
    title: gtk::Label,
    /// What the widgets show.
    view: RefCell<Option<CardView>>,
}

#[derive(Clone)]
pub struct NewTask {
    pub title: String,
    lane_id: String,
    pub lane_name: String,
    at_top: bool,
    /// Whether it comes from the toolbar's form, and not from the one inside a lane.
    from_form: bool,
}

/// The form behind the toolbar's button, for a work item in any lane.
struct TaskForm {
    button: gtk::MenuButton,
    title: gtk::Entry,
    lane: gtk::DropDown,
    create: gtk::Button,
    sign: gtk::Label,
    /// The lanes to choose from, by id and name.
    lanes: RefCell<Vec<(String, String)>>,
    /// The lane that was chosen in a project that is not shown now.
    chosen: RefCell<HashMap<String, String>>,
}

/// The form inside a lane. There is one, which moves to the lane that needs it, so what is typed
/// in it outlives the cards around it.
struct Composer {
    root: gtk::Box,
    /// Why it is in another lane than the one it was opened in.
    note: gtk::Label,
    title: gtk::Entry,
    sign: gtk::Label,
    create: gtk::Button,
    cancel: gtk::Button,
    place: RefCell<Option<Place>>,
}

#[derive(Clone)]
struct Place {
    project_id: String,
    lane_id: String,
    lane_name: String,
    at_top: bool,
}

impl Board {
    pub fn new() -> Self {
        let form = TaskForm::new();
        let toolbar = hbox(10);
        toolbar.add_css_class("bb-toolbar");
        toolbar.append(&icons::icon(Icon::Layers));
        toolbar.append(&label("Work items", "bb-heading"));
        let count = gtk::Label::new(None);
        count.add_css_class("bb-count");
        count.set_valign(gtk::Align::Center);
        toolbar.append(&count);
        toolbar.append(&spacer());
        toolbar.append(&form.button);

        let lanes = hbox(15);
        lanes.add_css_class("bb-lanes");
        let scroll = gtk::ScrolledWindow::builder()
            .vscrollbar_policy(gtk::PolicyType::Never)
            .vexpand(true)
            .child(&lanes)
            .build();

        Self {
            toolbar,
            count,
            form,
            scroll,
            lanes,
            project_id: RefCell::new(None),
            columns: RefCell::new(Vec::new()),
            cards: RefCell::new(HashMap::new()),
            composer: Composer::new(),
            unsent: RefCell::default(),
            keep_place: Cell::new(false),
        }
    }
}

impl TaskForm {
    fn new() -> Self {
        let content = widgets::form("New work item");
        let title = widgets::entry("Title", "Title of the new work item");
        let lane = widgets::select(&[], 0, "Lane");
        let create = widgets::text_button("Create", "bb-primary");
        content.append(&title);
        let foot = hbox(8);
        lane.set_hexpand(true);
        foot.append(&lane);
        foot.append(&create);
        content.append(&foot);
        let sign = widgets::sign();
        content.append(&sign);
        Self {
            button: widgets::primary_popover_button("Add work item", &content),
            title,
            lane,
            create,
            sign,
            lanes: RefCell::default(),
            chosen: RefCell::default(),
        }
    }
}

impl Composer {
    fn new() -> Self {
        let root = vbox(8);
        root.add_css_class("bb-composer");
        let title = widgets::entry("Title", "Title of the new task");
        let create = widgets::text_button("Create", "bb-primary");
        let cancel = widgets::text_button("Cancel", "bb-secondary");
        let foot = hbox(8);
        foot.append(&create);
        foot.append(&cancel);
        let note = widgets::paragraph("", "bb-composer-note");
        note.set_visible(false);
        root.append(&note);
        let sign = widgets::sign();
        root.append(&title);
        root.append(&foot);
        root.append(&sign);
        Self {
            root,
            note,
            title,
            sign,
            create,
            cancel,
            place: RefCell::new(None),
        }
    }
}

impl Composer {
    /// The text cursor and the other end of the selection, while someone types here.
    fn selection(&self) -> Option<(i32, i32)> {
        let title = &self.title;
        title.focus_child()?.has_focus().then(|| {
            let cursor = title.position();
            match title.selection_bounds() {
                Some((start, end)) if cursor == start => (end, start),
                Some(bounds) => bounds,
                None => (cursor, cursor),
            }
        })
    }
}

impl Card {
    fn new() -> Self {
        // The button is a little larger than what is painted, so that the focus ring fits inside
        // it and a scrolling lane never cuts it off.
        let face = vbox(0);
        face.add_css_class("bb-card-face");
        let top = hbox(8);
        let kind = hbox(0);
        let id = label("", "bb-id");
        top.append(&kind);
        top.append(&id);
        face.append(&top);
        let title = widgets::paragraph("", "bb-card-title");
        face.append(&title);
        let button = gtk::Button::new();
        button.set_child(Some(&face));
        button.add_css_class("bb-card");
        Self {
            button,
            face,
            kind,
            id,
            title,
            view: RefCell::new(None),
        }
    }

    /// Changes the parts that show something else than `view`. The others stay, and with them a
    /// tooltip that is open.
    fn show(&self, view: CardView) {
        let before = self.view.replace(Some(view));
        let view = self.view.borrow();
        let (before, Some(view)) = (before.as_ref(), view.as_ref()) else {
            return;
        };
        if before.map(|before| before.kind) != Some(view.kind) {
            widgets::clear(&self.kind);
            let kind = icons::kind(view.kind);
            kind.set_can_target(true);
            kind.set_tooltip_text(Some(view.kind.label()));
            self.kind.append(&kind);
        }
        self.id.set_text(&view.id);
        self.title.set_text(&view.title);
        if before.map(|before| &before.chips) != Some(&view.chips) {
            if let Some(chips) = self.title.next_sibling() {
                self.face.remove(&chips);
            }
            if !view.chips.is_empty() {
                let row = widgets::chip_row(&view.chips);
                row.add_css_class("bb-chips");
                self.face.append(&row);
            }
        }
        for (class, wanted) in [("bb-done", view.done), ("bb-selected", view.selected)] {
            if wanted {
                self.button.add_css_class(class);
            } else {
                self.button.remove_css_class(class);
            }
        }
        if before.map(|before| &before.name) != Some(&view.name) {
            self.button
                .update_property(&[accessible::Property::Label(&view.name)]);
        }
    }

    fn shows(&self, view: &CardView) -> bool {
        self.view.borrow().as_ref() == Some(view)
    }
}

impl Column {
    fn show_head(&self, lane: &Lane, count: usize) {
        self.count.set_text(&count.to_string());
        let head = Some((lane.name.clone(), lane.status));
        if *self.shown.borrow() == head {
            return;
        }
        self.shown.replace(head);
        self.name.set_text(&lane.name);
        widgets::clear(&self.ring);
        let ring = icons::status(lane.status);
        ring.set_can_target(true);
        ring.set_tooltip_text(Some(&format!("Status: {}", lane.status.label())));
        self.ring.append(&ring);
        icons::name_control(&self.add, &format!("New task at the top of {}", lane.name));
        self.new_task
            .update_property(&[accessible::Property::Label(&format!(
                "New task at the end of {}",
                lane.name
            ))]);
    }
}

enum Focus {
    /// On the card of this task.
    Card(String),
    /// Where the card was: its lane and its number there.
    Near(Option<(String, usize)>),
}

impl App {
    pub fn connect_board(self: &Rc<Self>) {
        let (form, composer) = (&self.board.form, &self.board.composer);
        let app = Rc::clone(self);
        form.title.connect_activate(move |_| app.submit_task_form());
        let app = Rc::clone(self);
        form.create.connect_clicked(move |_| app.submit_task_form());
        let app = Rc::clone(self);
        composer
            .title
            .connect_activate(move |_| app.submit_composer());
        let app = Rc::clone(self);
        composer
            .create
            .connect_clicked(move |_| app.submit_composer());
        let app = Rc::clone(self);
        composer
            .cancel
            .connect_clicked(move |_| app.close_composer());

        let keys = gtk::EventControllerKey::new();
        let app = Rc::clone(self);
        keys.connect_key_pressed(move |_, key, _, _| {
            if key == gdk::Key::Escape {
                app.close_composer();
                return glib::Propagation::Stop;
            }
            glib::Propagation::Proceed
        });
        composer.root.add_controller(keys);

        let app = Rc::clone(self);
        self.window.connect_focus_widget_notify(move |window| {
            if let Some(widget) = GtkWindowExt::focus(window) {
                app.reveal(&widget);
            }
        });
    }

    /// Shows the lanes and cards. Lanes in which nothing changed are not touched, and a card that
    /// changed or moved is still the same widget.
    pub fn render_board(self: &Rc<Self>) {
        let board = &self.board;
        let state = self.state.borrow();
        let Some(project) = state.active_project() else {
            return;
        };
        board.count.set_text(&state.tasks.len().to_string());
        self.fill_lane_choice(&state);
        let focus = self.focused_card();
        let typing = self.board.composer.selection();
        let across = board.scroll.hadjustment().value();
        let other_project = {
            let before = board.project_id.replace(Some(project.id.clone()));
            before.as_ref() != Some(&project.id)
        };

        // While the lanes are being changed, `reveal` finds none to scroll.
        let mut before = board.columns.take();
        let mut cards = board.cards.take();
        let mut columns = Vec::with_capacity(state.lanes.len());
        for lane in &state.lanes {
            let known = before.iter().position(|column| column.lane_id == lane.id);
            columns.push(match known {
                Some(at) => before.remove(at),
                None => self.column(lane),
            });
        }
        // GTK would look for another place for the focus of a widget that leaves its parent, and
        // move it there after the frame. So such a widget gives it up first.
        let let_go = || GtkWindowExt::set_focus(&self.window, None::<&gtk::Widget>);
        let composer = &board.composer.root;
        for column in &before {
            if column.root.focus_child().is_some() {
                let_go();
            }
            if composer.parent().as_ref() == Some(column.list.upcast_ref()) {
                column.list.remove(composer);
            }
            // Its tasks are in another lane now, and their cards go there.
            for id in column.tasks.borrow().iter() {
                if let Some(card) = cards.get(id) {
                    column.list.remove(&card.button);
                }
            }
            board.lanes.remove(&column.root);
        }

        let today = today();
        let unsaved = self.unsaved_tasks();
        let mut changes = Vec::new();
        for (column, lane) in columns.iter().zip(&state.lanes) {
            let views = state.card_views(lane, &today, &unsaved);
            column.show_head(lane, views.len());
            let tasks = column.tasks.borrow();
            let same = tasks.len() == views.len()
                && tasks.iter().zip(&views).all(|(id, view)| {
                    *id == view.task_id && cards.get(id).is_some_and(|card| card.shows(view))
                });
            if !same {
                changes.push((column, views, Anchor::new(&column.scroll, &column.list)));
            }
        }
        // First all that leave a lane, because some of them come back in another one.
        for (column, views, _) in &changes {
            let stay: HashSet<&String> = views.iter().map(|view| &view.task_id).collect();
            for id in column.tasks.borrow().iter().filter(|id| !stay.contains(id)) {
                if let Some(card) = cards.get(id) {
                    if focus.as_ref() == Some(id) {
                        let_go();
                    }
                    column.list.remove(&card.button);
                }
            }
        }
        let gone = |id: &String| !state.tasks.iter().any(|task| task.id == *id);
        let focus = focus.map(|id| match gone(&id) {
            true => Focus::Near(place_of(&columns, &id)),
            false => Focus::Card(id),
        });
        let mut touched = 0;
        for (column, views, anchor) in changes {
            let mut above = (composer.parent().as_ref() == Some(column.list.upcast_ref()))
                .then(|| composer.clone().upcast::<gtk::Widget>())
                .filter(|composer| composer.prev_sibling().is_none());
            column
                .tasks
                .replace(views.iter().map(|view| view.task_id.clone()).collect());
            for view in views {
                let card = cards
                    .entry(view.task_id.clone())
                    .or_insert_with(|| self.card(&view.task_id));
                if !card.shows(&view) {
                    card.show(view);
                    touched += 1;
                }
                let button = card.button.clone().upcast();
                widgets::place_after(&column.list, &button, above.as_ref());
                above = Some(button);
            }
            if let Some(anchor) = anchor {
                anchor.settle();
            }
        }
        if touched > 0 {
            glib::g_debug!("bloody-board", "{touched} cards changed");
        }
        let known: HashSet<&String> = state.tasks.iter().map(|task| &task.id).collect();
        cards.retain(|id, _| known.contains(id));

        let mut above = None;
        for column in &columns {
            let root = column.root.clone().upcast();
            widgets::place_after(&board.lanes, &root, above.as_ref());
            above = Some(root);
        }
        board.cards.replace(cards);
        board.columns.replace(columns);
        self.place_composer(&state);
        drop(state);

        if let Some(focus) = focus {
            self.give_focus_back(focus);
        }
        if let (Some((start, end)), None) = (typing, board.composer.selection()) {
            // Its lane is gone, and it went to another one.
            board.keep_place.set(true);
            board.composer.title.grab_focus_without_selecting();
            board.composer.title.select_region(start, end);
            board.keep_place.set(false);
        }
        board
            .scroll
            .hadjustment()
            .set_value(if other_project { 0.0 } else { across });
    }

    /// The task whose card has the keyboard focus.
    fn focused_card(&self) -> Option<String> {
        let focus = GtkWindowExt::focus(&self.window)?;
        let cards = self.board.cards.borrow();
        let mut cards = cards.iter();
        let card = cards.find(|(_, card)| *card.button.upcast_ref::<gtk::Widget>() == focus);
        card.map(|(id, _)| id.clone())
    }

    /// GTK drops the focus of a card that goes to another lane. One whose card is gone goes to the
    /// card that took its place.
    fn give_focus_back(&self, focus: Focus) {
        let board = &self.board;
        board.keep_place.set(true);
        match focus {
            Focus::Card(id) => {
                let cards = board.cards.borrow();
                if let Some(card) = cards.get(&id).filter(|card| !card.button.has_focus()) {
                    card.button.grab_focus();
                }
            }
            Focus::Near(place) => {
                let columns = board.columns.borrow();
                let column = place.as_ref().and_then(|(lane_id, at)| {
                    let column = columns.iter().find(|column| column.lane_id == *lane_id);
                    column.map(|column| (column, *at))
                });
                match column {
                    Some((column, at)) => {
                        let cards = board.cards.borrow();
                        let tasks = column.tasks.borrow();
                        let near = tasks.get(at).or(tasks.last());
                        match near.and_then(|id| cards.get(id)) {
                            Some(card) => card.button.grab_focus(),
                            None => column.add.grab_focus(),
                        }
                    }
                    None => board.form.button.grab_focus(),
                };
            }
        }
        board.keep_place.set(false);
    }

    pub fn focus_card(&self, task_id: &str) {
        if let Some(card) = self.board.cards.borrow().get(task_id) {
            card.button.grab_focus();
        }
    }

    /// Gives the focus to a task's card and scrolls the board and its lane to it.
    pub fn show_card(&self, task_id: &str) {
        self.focus_card(task_id);
        let columns = self.board.columns.borrow();
        let Some((lane_id, _)) = place_of(&columns, task_id) else {
            return;
        };
        let Some(column) = columns.iter().find(|column| column.lane_id == lane_id) else {
            return;
        };
        let (scroll, lanes) = (self.board.scroll.clone(), self.board.lanes.clone());
        // `reveal` scrolls the lane. A new lane has no place before the next frame.
        let first_frame = Cell::new(true);
        column.root.add_tick_callback(move |lane, _| {
            if first_frame.replace(false) {
                return glib::ControlFlow::Continue;
            }
            if let Some(bounds) = lane.compute_bounds(&lanes) {
                let left = f64::from(bounds.x());
                let right = left + f64::from(bounds.width());
                let at = scroll.hadjustment();
                // This also ends GTK's own way there, which began when the lane had no place yet.
                at.set_value(at.value().max(right - at.page_size()).min(left));
            }
            glib::ControlFlow::Break
        });
    }

    /// Gives the focus back to a widget and scrolls nothing.
    pub fn focus_in_place(&self, widget: &gtk::Widget) {
        let board = &self.board;
        let across = board.scroll.hadjustment().value();
        board.keep_place.set(true);
        match widget.downcast_ref::<gtk::Text>() {
            // Its cursor and selection stay too.
            Some(text) => text.grab_focus_without_selecting(),
            None => widget.grab_focus(),
        };
        board.keep_place.set(false);
        board.scroll.hadjustment().set_value(across);
    }

    /// An empty lane.
    fn column(self: &Rc<Self>, lane: &Lane) -> Column {
        let head = hbox(8);
        head.add_css_class("bb-lane-head");
        let ring = hbox(0);
        ring.set_valign(gtk::Align::Center);
        head.append(&ring);
        let name = label("", "bb-heading");
        head.append(&name);
        let count = gtk::Label::new(None);
        count.add_css_class("bb-count");
        count.set_valign(gtk::Align::Center);
        head.append(&count);
        head.append(&spacer());
        let add = widgets::icon_button(Icon::Plus, "");
        let app = Rc::clone(self);
        let lane_id = lane.id.clone();
        add.connect_clicked(move |_| app.open_composer(&lane_id, true));
        head.append(&add);

        let list = vbox(0);
        list.add_css_class("bb-cards");
        let new_task = gtk::Button::new();
        new_task.add_css_class("bb-new-task");
        let row = hbox(8);
        row.append(&icons::icon(Icon::Plus));
        row.append(&label("New task", "bb-new-task-text"));
        new_task.set_child(Some(&row));
        let app = Rc::clone(self);
        let lane_id = lane.id.clone();
        new_task.connect_clicked(move |_| app.open_composer(&lane_id, false));
        list.append(&new_task);

        let scroll = gtk::ScrolledWindow::builder()
            .hscrollbar_policy(gtk::PolicyType::Never)
            .vexpand(true)
            .child(&list)
            .build();
        if let Some(viewport) = scroll.child().and_downcast::<gtk::Viewport>() {
            // `reveal` does this, with room for the fade.
            viewport.set_scroll_to_focus(false);
        }

        let fade = vbox(0);
        fade.add_css_class("bb-fade");
        fade.set_height_request(FADE);
        fade.set_valign(gtk::Align::End);
        fade.set_can_target(false);
        let show_fade = {
            let fade = fade.clone();
            move |at: &gtk::Adjustment| {
                fade.set_opacity(if at.value() + at.page_size() + 1.0 < at.upper() {
                    1.0
                } else {
                    0.0
                });
            }
        };
        let position = scroll.vadjustment();
        position.connect_changed(show_fade.clone());
        position.connect_value_changed(show_fade);
        let body = gtk::Overlay::new();
        body.set_child(Some(&scroll));
        body.add_overlay(&fade);

        let root = vbox(0);
        root.add_css_class("bb-lane");
        root.set_width_request(LANE_WIDTH);
        root.append(&head);
        root.append(&body);
        Column {
            lane_id: lane.id.clone(),
            root,
            shown: RefCell::new(None),
            ring,
            name,
            count,
            tasks: RefCell::default(),
            list,
            add,
            new_task,
            scroll,
        }
    }

    fn card(self: &Rc<Self>, task_id: &str) -> Card {
        let card = Card::new();
        let app = Rc::clone(self);
        let id = task_id.to_string();
        card.button.connect_clicked(move |_| app.open_task(&id));
        card
    }

    /// Scrolls a lane so that the focused card or form in it is in view, clear of the fade.
    fn reveal(self: &Rc<Self>, focused: &gtk::Widget) {
        if self.board.keep_place.get() {
            return;
        }
        let mut item = focused.clone();
        let scroll = loop {
            let Some(parent) = item.parent() else { return };
            let columns = self.board.columns.borrow();
            let column = columns.iter().find(|column| column.list == parent);
            if let Some(column) = column {
                break column.scroll.clone();
            }
            item = parent;
        };
        // A new card has no size before the next frame.
        let first_frame = Cell::new(true);
        item.add_tick_callback(move |item, _| {
            if first_frame.replace(false) {
                return glib::ControlFlow::Continue;
            }
            if let Some(bounds) = item.parent().and_then(|list| item.compute_bounds(&list)) {
                let at = scroll.vadjustment();
                let top = f64::from(bounds.y());
                let bottom = top + f64::from(bounds.height()) + f64::from(FADE);
                if top < at.value() {
                    at.set_value(top);
                } else if bottom > at.value() + at.page_size() {
                    at.set_value((bottom - at.page_size()).min(top));
                }
            }
            glib::ControlFlow::Break
        });
    }

    // New work items

    fn fill_lane_choice(&self, state: &BoardState) {
        let form = &self.board.form;
        let lanes: Vec<(String, String)> = state
            .lanes
            .iter()
            .map(|lane| (lane.id.clone(), lane.name.clone()))
            .collect();
        if *form.lanes.borrow() == lanes {
            return;
        }
        let before = form.lanes.replace(lanes);
        let mut chosen = form.chosen.borrow_mut();
        if let (Some(project), Some((lane, _))) = (
            self.board.project_id.borrow().as_ref(),
            before.get(form.lane.selected() as usize),
        ) {
            chosen.insert(project.clone(), lane.clone());
        }
        let wanted = state
            .selected_project_id
            .as_ref()
            .and_then(|project| chosen.remove(project))
            .and_then(|id| state.lanes.iter().position(|lane| lane.id == id));
        let first_open = state
            .lanes
            .iter()
            .position(|lane| lane.status == TaskStatus::Todo)
            .unwrap_or(0);
        let names: Vec<&str> = state.lanes.iter().map(|lane| lane.name.as_str()).collect();
        form.lane.set_model(Some(&gtk::StringList::new(&names)));
        form.lane.set_selected(wanted.unwrap_or(first_open) as u32);
    }

    pub fn open_task_form(&self) {
        if self.state.borrow().active_project().is_some() {
            self.board.form.button.popup();
            self.board.form.title.grab_focus();
        }
    }

    pub fn submit_task_form(self: &Rc<Self>) {
        let form = &self.board.form;
        let lane = form.lane.selected() as usize;
        let Some((lane_id, lane_name)) = form.lanes.borrow().get(lane).cloned() else {
            return;
        };
        let title = form.title.text().to_string();
        form.title.set_text("");
        self.create_task(NewTask {
            title,
            lane_id,
            lane_name,
            at_top: false,
            from_form: true,
        });
    }

    /// What is typed for new work items: in the form of the toolbar and in the one inside a lane.
    pub fn typed_titles(&self) -> [String; 2] {
        let (form, composer) = (&self.board.form, &self.board.composer);
        let open = composer.place.borrow().is_some();
        let composed = if open {
            composer.title.text().trim().to_string()
        } else {
            String::new()
        };
        [form.title.text().trim().to_string(), composed]
    }

    /// The titles of work items that could not be created and are in no form any more.
    pub fn unsent_titles(&self) -> Vec<String> {
        let unsent = self.board.unsent.borrow();
        unsent.iter().map(|new| new.title.clone()).collect()
    }

    fn open_composer(&self, lane_id: &str, at_top: bool) {
        let state = self.state.borrow();
        let Some(lane) = state.lanes.iter().find(|lane| lane.id == lane_id) else {
            return;
        };
        let composer = &self.board.composer;
        self.detach_composer();
        composer.note.set_visible(false);
        composer.place.replace(Some(Place {
            project_id: lane.project_id.clone(),
            lane_id: lane.id.clone(),
            lane_name: lane.name.clone(),
            at_top,
        }));
        self.place_composer(&state);
        drop(state);
        composer.title.grab_focus();
    }

    fn close_composer(&self) {
        let composer = &self.board.composer;
        composer.title.set_text("");
        let place = composer.place.borrow().clone();
        self.detach_composer();
        composer.place.replace(None);
        let Some(place) = place else { return };
        let columns = self.board.columns.borrow();
        // Back to the button that opened it.
        match columns
            .iter()
            .find(|column| column.lane_id == place.lane_id)
        {
            Some(column) if place.at_top => column.add.grab_focus(),
            Some(column) => column.new_task.grab_focus(),
            None => false,
        };
    }

    /// Takes the composer out of its lane and keeps its text and place.
    fn detach_composer(&self) {
        let root = &self.board.composer.root;
        if let Some(list) = root.parent().and_downcast::<gtk::Box>() {
            list.remove(root);
        }
        for column in self.board.columns.borrow().iter() {
            column.new_task.set_visible(true);
        }
    }

    /// Puts the composer into its lane, unless it is there or belongs to another project. If the
    /// lane or the project is gone, it goes to the first lane there is and says so.
    fn place_composer(&self, state: &BoardState) {
        let composer = &self.board.composer;
        let Some(mut place) = composer.place.borrow().clone() else {
            return;
        };
        let columns = self.board.columns.borrow();
        let find = |id: &str| columns.iter().find(|column| column.lane_id == id);
        let mut column = find(&place.lane_id);
        if column.is_none() {
            let known = state.projects.iter().any(|p| p.id == place.project_id);
            if known && state.selected_project_id.as_ref() != Some(&place.project_id) {
                return;
            }
            if composer.title.text().trim().is_empty() {
                composer.place.replace(None);
                return;
            }
            let Some(lane) = state.lanes.first() else {
                return;
            };
            composer.note.set_text(&if known {
                format!(
                    "The lane “{}” is gone. This will go to “{}” now.",
                    place.lane_name, lane.name
                )
            } else {
                format!(
                    "The project for this task is gone. It will go to “{}” in this project now.",
                    lane.name
                )
            });
            composer.note.set_visible(true);
            place = Place {
                project_id: lane.project_id.clone(),
                lane_id: lane.id.clone(),
                lane_name: lane.name.clone(),
                at_top: true,
            };
            column = find(&place.lane_id);
            composer.place.replace(Some(place.clone()));
        }
        let Some(column) = column else {
            return;
        };
        if composer.root.parent().as_ref() == Some(column.list.upcast_ref()) {
            return;
        }
        if place.at_top {
            column.list.prepend(&composer.root);
        } else {
            column.list.append(&composer.root);
            column.new_task.set_visible(false);
        }
    }

    pub fn submit_composer(self: &Rc<Self>) {
        let composer = &self.board.composer;
        let Some(place) = composer.place.borrow().clone() else {
            return;
        };
        let title = composer.title.text().to_string();
        composer.title.set_text("");
        self.create_task(NewTask {
            title,
            lane_id: place.lane_id,
            lane_name: place.lane_name,
            at_top: place.at_top,
            from_form: false,
        });
        // Ready for the next one.
        composer.title.grab_focus();
    }

    fn entry_of(&self, new: &NewTask) -> (&gtk::Entry, &gtk::Label) {
        let (form, composer) = (&self.board.form, &self.board.composer);
        match new.from_form {
            true => (&form.title, &form.sign),
            false => (&composer.title, &composer.sign),
        }
    }

    /// Whether the form of a new work item is still there for the same lane.
    fn is_in_place(&self, new: &NewTask) -> bool {
        let (form, composer) = (&self.board.form, &self.board.composer);
        if new.from_form {
            let lanes = form.lanes.borrow();
            let lane = lanes.get(form.lane.selected() as usize);
            lane.is_some_and(|(id, _)| *id == new.lane_id)
        } else {
            let place = composer.place.borrow();
            place.as_ref().is_some_and(|p| p.lane_id == new.lane_id)
        }
    }

    /// Creates a work item. Its form has been emptied, so that the next title can be typed and a
    /// second Return creates nothing. If it fails, the title comes back.
    fn create_task(self: &Rc<Self>, new: NewTask) {
        let (_, sign) = self.entry_of(&new);
        if new.title.trim().is_empty() && self.is_changing_at(sign) {
            return;
        }
        let item = ("New work item".to_string(), new.title.trim().to_string());
        let underway = self.underway(Some(item), SignAt::Label(sign.clone()));
        let app = Rc::clone(self);
        glib::spawn_future_local(async move {
            let (lane, title, at_top) = (new.lane_id.clone(), new.title.clone(), new.at_top);
            let create = move |bridge: &Bridge| bridge.create_task(&lane, &title, at_top);
            let doing = format!("Creating “{}”", new.title.trim());
            match underway.write(&doing, create).await {
                Ok(task) => app.task_created(&new, &task).await,
                Err(err) => {
                    app.take_title_back(new);
                    app.show_bridge_error(&err);
                }
            }
        });
    }

    async fn task_created(self: &Rc<Self>, new: &NewTask, task: &Task) {
        let (form, composer) = (&self.board.form, &self.board.composer);
        if !new.from_form {
            if self.is_in_place(new) {
                composer.note.set_visible(false);
            }
            return self.refreshed().await;
        }
        let popover = form.button.popover();
        let waited = form.title.text().is_empty() && popover.is_some_and(|p| p.is_mapped());
        if waited {
            form.button.popdown();
        }
        self.refreshed().await;
        // The popover has given the focus back to its button.
        if waited
            && form
                .button
                .focus_child()
                .is_some_and(|child| child.has_focus())
        {
            self.focus_card(&task.id);
        }
    }

    /// Puts the title of a work item that was not created back into its form, or into a banner if
    /// something else is there by now.
    fn take_title_back(&self, new: NewTask) {
        let (entry, _) = self.entry_of(&new);
        if entry.text().is_empty() && self.is_in_place(&new) {
            entry.set_text(&new.title);
            entry.set_position(-1);
        } else if !new.title.trim().is_empty() {
            self.board.unsent.borrow_mut().push(new);
            self.show_unsent_notice();
        }
    }

    fn take_unsent(&self) -> Option<NewTask> {
        let mut unsent = self.board.unsent.borrow_mut();
        let first = (!unsent.is_empty()).then(|| unsent.remove(0));
        drop(unsent);
        self.show_unsent_notice();
        first
    }

    /// Returns false when there is none.
    pub fn retry_unsent(self: &Rc<Self>) -> bool {
        let unsent = self.take_unsent();
        let found = unsent.is_some();
        if let Some(new) = unsent {
            self.create_task(new);
        }
        found
    }

    pub fn discard_unsent(&self) {
        self.take_unsent();
    }
}

/// The lane of the task's card and its number there.
fn place_of(columns: &[Column], task_id: &str) -> Option<(String, usize)> {
    columns.iter().find_map(|column| {
        let tasks = column.tasks.borrow();
        let at = tasks.iter().position(|id| id == task_id)?;
        Some((column.lane_id.clone(), at))
    })
}

/// Today as `YYYY-MM-DD`, in the user's time zone.
fn today() -> String {
    glib::DateTime::now_local()
        .and_then(|now| now.format("%Y-%m-%d"))
        .map(|text| text.to_string())
        .unwrap_or_default()
}
