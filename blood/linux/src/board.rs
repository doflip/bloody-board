//! The board: the toolbar, the lanes with their cards, and the forms for new work items.

use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;

use gtk::prelude::*;
use gtk::{accessible, gdk, glib};
use gtk4 as gtk;

use crate::bridge::{Lane, Task, TaskStatus};
use crate::icons::{self, Icon};
use crate::state::{BoardState, card_chips, card_name, display_task_id, is_task_done};
use crate::ui::App;
use crate::widgets::{self, hbox, label, spacer, vbox};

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
    cards: RefCell<HashMap<String, gtk::Button>>,
    composer: Composer,
}

struct Column {
    lane_id: String,
    list: gtk::Box,
    /// Opens the composer at the top.
    add: gtk::Button,
    /// Opens it at the end.
    new_task: gtk::Button,
    scroll: gtk::ScrolledWindow,
}

/// The form behind the toolbar's button, for a work item in any lane.
struct TaskForm {
    button: gtk::MenuButton,
    title: gtk::Entry,
    lane: gtk::DropDown,
    create: gtk::Button,
}

/// The form inside a lane. There is one, which moves to the lane that needs it, so what is typed
/// in it outlives the cards around it.
struct Composer {
    root: gtk::Box,
    title: gtk::Entry,
    create: gtk::Button,
    cancel: gtk::Button,
    place: RefCell<Option<Place>>,
}

#[derive(Clone)]
struct Place {
    lane_id: String,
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
        Self {
            button: widgets::primary_popover_button("Add work item", &content),
            title,
            lane,
            create,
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
        root.append(&title);
        root.append(&foot);
        Self {
            root,
            title,
            create,
            cancel,
            place: RefCell::new(None),
        }
    }
}

fn scrolled_value(scroll: &gtk::ScrolledWindow) -> f64 {
    scroll.vadjustment().value()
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

    pub fn render_board(self: &Rc<Self>) {
        let board = &self.board;
        let state = self.state.borrow();
        let Some(project) = state.active_project() else {
            return;
        };
        board.count.set_text(&state.tasks.len().to_string());
        self.fill_lane_choice(&state);

        if board.project_id.replace(Some(project.id.clone())).as_ref() != Some(&project.id) {
            board.scroll.hadjustment().set_value(0.0);
        }
        let scrolled: HashMap<String, f64> = board
            .columns
            .take()
            .into_iter()
            .map(|column| (column.lane_id, scrolled_value(&column.scroll)))
            .collect();
        self.detach_composer();
        widgets::clear(&board.lanes);

        let today = today();
        let mut cards = HashMap::with_capacity(state.tasks.len());
        let mut columns = Vec::with_capacity(state.lanes.len());
        for lane in &state.lanes {
            let tasks = state.tasks_in_lane(&lane.id);
            let scrolled = scrolled.get(&lane.id).copied().unwrap_or_default();
            let (root, column) = self.lane(lane, tasks.len(), scrolled);
            for task in tasks {
                let card = self.card(&state, &project.key, lane, task, &today);
                column.list.append(&card);
                cards.insert(task.id.clone(), card);
            }
            column.list.append(&column.new_task);
            board.lanes.append(&root);
            columns.push(column);
        }
        board.cards.replace(cards);
        board.columns.replace(columns);
        drop(state);
        self.place_composer();
    }

    /// Marks the card of the open task.
    pub fn mark_selected_card(&self) {
        let state = self.state.borrow();
        for (id, card) in self.board.cards.borrow().iter() {
            if state.selected_task_id.as_ref() == Some(id) {
                card.add_css_class("bb-selected");
            } else {
                card.remove_css_class("bb-selected");
            }
        }
    }

    pub fn focus_card(&self, task_id: &str) {
        if let Some(card) = self.board.cards.borrow().get(task_id) {
            card.grab_focus();
        }
    }

    /// An empty lane, and the widget to put on the board.
    fn lane(self: &Rc<Self>, lane: &Lane, count: usize, scrolled: f64) -> (gtk::Widget, Column) {
        let head = hbox(8);
        head.add_css_class("bb-lane-head");
        let ring = icons::status(lane.status);
        ring.set_can_target(true);
        ring.set_tooltip_text(Some(&format!("Status: {}", lane.status.label())));
        head.append(&ring);
        head.append(&label(&lane.name, "bb-heading"));
        let count = gtk::Label::new(Some(&count.to_string()));
        count.add_css_class("bb-count");
        count.set_valign(gtk::Align::Center);
        head.append(&count);
        head.append(&spacer());
        let add =
            widgets::icon_button(Icon::Plus, &format!("New task at the top of {}", lane.name));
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
        new_task.update_property(&[accessible::Property::Label(&format!(
            "New task at the end of {}",
            lane.name
        ))]);
        let app = Rc::clone(self);
        let lane_id = lane.id.clone();
        new_task.connect_clicked(move |_| app.open_composer(&lane_id, false));

        // The real upper end is set when the lane gets its size; until then nothing may clamp the
        // position that is carried over.
        let position = gtk::Adjustment::new(scrolled, 0.0, f64::from(i32::MAX), 40.0, 400.0, 0.0);
        let scroll = gtk::ScrolledWindow::builder()
            .hscrollbar_policy(gtk::PolicyType::Never)
            .vadjustment(&position)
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
        let column = Column {
            lane_id: lane.id.clone(),
            list,
            add,
            new_task,
            scroll,
        };
        (root.upcast(), column)
    }

    fn card(
        self: &Rc<Self>,
        state: &BoardState,
        project_key: &str,
        lane: &Lane,
        task: &Task,
        today: &str,
    ) -> gtk::Button {
        let chips = card_chips(task, &state.labels, &state.modules, today);
        // The button is a little larger than what is painted, so that the focus ring fits inside
        // it and a scrolling lane never cuts it off.
        let face = vbox(0);
        face.add_css_class("bb-card-face");
        let top = hbox(8);
        let kind = icons::kind(task.kind);
        kind.set_can_target(true);
        kind.set_tooltip_text(Some(task.kind.label()));
        top.append(&kind);
        top.append(&label(&display_task_id(project_key, task.number), "bb-id"));
        face.append(&top);
        face.append(&widgets::paragraph(&task.title, "bb-card-title"));
        if !chips.is_empty() {
            let row = widgets::chip_row(&chips);
            row.add_css_class("bb-chips");
            face.append(&row);
        }

        let card = gtk::Button::new();
        card.set_child(Some(&face));
        card.add_css_class("bb-card");
        if is_task_done(task) || lane.status == TaskStatus::Done {
            card.add_css_class("bb-done");
        }
        if state.selected_task_id.as_ref() == Some(&task.id) {
            card.add_css_class("bb-selected");
        }
        card.update_property(&[accessible::Property::Label(&card_name(
            project_key,
            task,
            &chips,
        ))]);
        let app = Rc::clone(self);
        let id = task.id.clone();
        card.connect_clicked(move |_| app.open_task(&id));
        card
    }

    /// Scrolls a lane so that the focused card or form in it is in view, clear of the fade.
    fn reveal(self: &Rc<Self>, focused: &gtk::Widget) {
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
        let first_frame = std::cell::Cell::new(true);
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
        let choice = &self.board.form.lane;
        let names: Vec<&str> = state.lanes.iter().map(|lane| lane.name.as_str()).collect();
        let columns = self.board.columns.borrow();
        let chosen = columns
            .get(choice.selected() as usize)
            .and_then(|column| state.lanes.iter().position(|l| l.id == column.lane_id));
        let first_open = state
            .lanes
            .iter()
            .position(|lane| lane.status == TaskStatus::Todo)
            .unwrap_or(0);
        choice.set_model(Some(&gtk::StringList::new(&names)));
        choice.set_selected(chosen.unwrap_or(first_open) as u32);
    }

    pub fn open_task_form(&self) {
        if self.state.borrow().active_project().is_some() {
            self.board.form.button.popup();
            self.board.form.title.grab_focus();
        }
    }

    fn submit_task_form(self: &Rc<Self>) {
        let form = &self.board.form;
        let lane = form.lane.selected() as usize;
        let lane_id = match self.state.borrow().lanes.get(lane) {
            Some(lane) => lane.id.clone(),
            None => return,
        };
        if let Some(task) = self.handle_create_task(&lane_id, &form.title, false) {
            form.button.popdown();
            // The popover gives the focus back first.
            let app = Rc::clone(self);
            glib::idle_add_local_once(move || app.focus_card(&task.id));
        }
    }

    fn open_composer(&self, lane_id: &str, at_top: bool) {
        self.detach_composer();
        self.board.composer.place.replace(Some(Place {
            lane_id: lane_id.to_string(),
            at_top,
        }));
        self.place_composer();
        self.board.composer.title.grab_focus();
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

    fn place_composer(&self) {
        let composer = &self.board.composer;
        let Some(place) = composer.place.borrow().clone() else {
            return;
        };
        let columns = self.board.columns.borrow();
        let Some(column) = columns
            .iter()
            .find(|column| column.lane_id == place.lane_id)
        else {
            return;
        };
        if place.at_top {
            column.list.prepend(&composer.root);
        } else {
            column.list.append(&composer.root);
            column.new_task.set_visible(false);
        }
    }

    fn submit_composer(self: &Rc<Self>) {
        let composer = &self.board.composer;
        let Some(place) = composer.place.borrow().clone() else {
            return;
        };
        let created = self.handle_create_task(&place.lane_id, &composer.title, place.at_top);
        if created.is_some() {
            // Ready for the next one.
            composer.title.grab_focus();
        }
    }

    fn handle_create_task(
        self: &Rc<Self>,
        lane_id: &str,
        entry: &gtk::Entry,
        at_top: bool,
    ) -> Option<Task> {
        let bridge = self.bridge_or_error()?;
        match bridge.create_task(lane_id, &entry.text(), at_top) {
            Ok(task) => {
                entry.set_text("");
                self.clear_error();
                self.refresh_from_core();
                Some(task)
            }
            Err(err) => {
                self.show_bridge_error(&err);
                None
            }
        }
    }
}

/// Today as `YYYY-MM-DD`, in the user's time zone.
fn today() -> String {
    glib::DateTime::now_local()
        .and_then(|now| now.format("%Y-%m-%d"))
        .map(|text| text.to_string())
        .unwrap_or_default()
}
