//! The panel of the open task.

use std::cell::RefCell;
use std::rc::Rc;

use gtk::prelude::*;
use gtk::{accessible, gdk, glib};
use gtk4 as gtk;

use crate::bridge::{Label, Lane, Module, Priority, Project, Task, TaskKind};
use crate::icons::{self, Icon};
use crate::state::{
    BoardState, apply_task_edits, display_task_id, label_chips, module_chip, save_task_changes,
};
use crate::ui::App;
use crate::widgets::{self, hbox, label, spacer, vbox};

pub struct Panel {
    pub root: gtk::Box,
    /// What the widgets were built from. They are built again only when it changes, so that text
    /// that is not saved yet outlives everything else that happens in the window.
    shown: RefCell<Option<Content>>,
    save: RefCell<Option<gtk::Button>>,
}

#[derive(Clone, PartialEq)]
struct Content {
    project: Project,
    task: Task,
    lanes: Vec<Lane>,
    labels: Vec<Label>,
    modules: Vec<Module>,
}

impl Content {
    fn of(state: &BoardState) -> Option<Self> {
        let mut content = Self {
            project: state.active_project()?.clone(),
            task: state.selected_task()?.clone(),
            lanes: state.lanes.clone(),
            labels: state.labels.clone(),
            modules: state.modules.clone(),
        };
        // Not shown here, and it changes whenever a card is added or moved above this one.
        content.project.sort_order = 0;
        content.task.sort_order = 0;
        Some(content)
    }
}

/// The widgets that hold the edited values.
struct Editor {
    title: gtk::TextView,
    lane: gtk::DropDown,
    kind: gtk::DropDown,
    priority: gtk::DropDown,
    due: gtk::Entry,
    notes: gtk::TextView,
}

impl Panel {
    pub fn new() -> Self {
        let root = vbox(0);
        root.add_css_class("bb-panel");
        root.set_visible(false);
        root.set_hexpand(false);
        Self {
            root,
            shown: RefCell::new(None),
            save: RefCell::new(None),
        }
    }

    pub fn is_open(&self) -> bool {
        self.shown.borrow().is_some()
    }
}

fn all_text(view: &gtk::TextView) -> String {
    let buffer = view.buffer();
    let (start, end) = buffer.bounds();
    buffer.text(&start, &end, false).to_string()
}

fn text_view(text: &str, name: &str) -> gtk::TextView {
    let view = gtk::TextView::new();
    view.set_wrap_mode(gtk::WrapMode::WordChar);
    // Tab goes to the next control, as everywhere else in the window.
    view.set_accepts_tab(false);
    view.buffer().set_text(text);
    // Undo must not go back to the empty text before this one.
    view.buffer().set_enable_undo(false);
    view.buffer().set_enable_undo(true);
    view.update_property(&[accessible::Property::Label(name)]);
    view
}

/// The title's field, as high as its text. A text view only knows its height once it has been
/// shown, so a hidden label with the same text and style makes the room.
fn growing(view: &gtk::TextView) -> gtk::Overlay {
    let room = gtk::Label::builder()
        .accessible_role(gtk::AccessibleRole::Presentation)
        .wrap(true)
        .wrap_mode(gtk::pango::WrapMode::WordChar)
        .xalign(0.0)
        // It takes the panel's width and never asks for more.
        .max_width_chars(1)
        .opacity(0.0)
        .build();
    room.add_css_class("bb-title");
    room.set_text(&all_text(view));
    let label = room.clone();
    view.buffer().connect_changed(move |buffer| {
        let (start, end) = buffer.bounds();
        label.set_text(&buffer.text(&start, &end, false));
    });
    let field = gtk::Overlay::new();
    field.add_css_class("bb-title-field");
    field.set_child(Some(&room));
    field.add_overlay(view);
    field
}

/// A property: icon and name on the left, value on the right, a rule below.
fn property(icon: Icon, name: &str, value: &impl IsA<gtk::Widget>) -> gtk::Box {
    let row = hbox(10);
    row.add_css_class("bb-property");
    row.append(&icons::icon(icon));
    row.append(&label(name, "bb-property-name"));
    row.append(&spacer());
    row.append(value);
    row
}

/// The due date as text, with a calendar to pick it from.
fn due_field(date: Option<&str>) -> (gtk::Box, gtk::Entry) {
    let entry = widgets::entry("YYYY-MM-DD", "Due date");
    entry.set_text(date.unwrap_or_default());
    entry.add_css_class("bb-mono");
    entry.set_width_chars(10);
    entry.set_max_width_chars(10);
    entry.set_valign(gtk::Align::Center);

    let calendar = gtk::Calendar::new();
    let button =
        widgets::popover_button(&icons::icon(Icon::Calendar), "bb-field-button", &calendar);
    icons::name_control(&button, "Choose the due date");
    let picked = {
        let entry = entry.clone();
        let button = button.downgrade();
        calendar.connect_day_selected(move |calendar| {
            if let Ok(day) = calendar.date().format("%Y-%m-%d") {
                entry.set_text(&day);
            }
            if let Some(button) = button.upgrade() {
                button.popdown();
            }
        })
    };
    if let Some(popover) = button.popover() {
        let entry = entry.clone();
        popover.connect_show(move |_| {
            let mut parts = entry
                .text()
                .split('-')
                .map(str::parse::<i32>)
                .collect::<Vec<_>>();
            parts.resize(3, Ok(0));
            let written = match parts.as_slice() {
                [Ok(year), Ok(month), Ok(day)] => {
                    glib::DateTime::from_local(*year, *month, *day, 0, 0, 0.0).ok()
                }
                _ => None,
            };
            if let Some(date) = written.or_else(|| glib::DateTime::now_local().ok()) {
                calendar.block_signal(&picked);
                calendar.set_date(Some(&date));
                calendar.unblock_signal(&picked);
            }
        });
    }
    let field = hbox(4);
    field.append(&entry);
    field.append(&button);
    (field, entry)
}

fn created(task: &Task) -> String {
    glib::DateTime::from_unix_local(task.created_at / 1000)
        .and_then(|at| at.format("Created %b %-d, %Y at %H:%M"))
        .map(|text| text.to_string())
        .unwrap_or_default()
}

fn position<T: PartialEq>(options: &[T], value: &T) -> usize {
    options.iter().position(|each| each == value).unwrap_or(0)
}

impl App {
    /// Shows the open task, or hides the panel when there is none.
    pub fn render_panel(self: &Rc<Self>) {
        let content = Content::of(&self.state.borrow());
        if *self.panel.shown.borrow() != content {
            self.fill_panel(content);
        }
        self.update_sidebar_visibility();
    }

    fn fill_panel(self: &Rc<Self>, content: Option<Content>) {
        let panel = &self.panel;
        widgets::clear(&panel.root);
        panel.save.replace(None);
        panel.root.set_visible(content.is_some());
        panel.shown.replace(content.clone());
        let Some(content) = content else { return };
        let task = &content.task;

        let top = hbox(8);
        top.add_css_class("bb-panel-top");
        top.append(&widgets::project_mark(&content.project, 14));
        let project = label(&content.project.name, "bb-crumb");
        // The panel is as wide as its parts want to be, so a long name must not want too much.
        project.set_max_width_chars(28);
        top.append(&project);
        top.append(&icons::sized_icon(Icon::Next, 12));
        let id = label(
            &display_task_id(&content.project.key, task.number),
            "bb-crumb",
        );
        id.set_ellipsize(gtk::pango::EllipsizeMode::None);
        id.set_selectable(true);
        id.set_focusable(false);
        top.append(&id);
        top.append(&spacer());
        let close = widgets::icon_button(Icon::Close, "Close the panel");
        let app = Rc::clone(self);
        close.connect_clicked(move |_| app.close_task());
        top.append(&close);
        panel.root.append(&top);

        let title = text_view(&task.title, "Title");
        title.add_css_class("bb-title");
        panel.root.append(&growing(&title));

        let rows = vbox(0);
        rows.add_css_class("bb-properties");
        let lane_names: Vec<&str> = content.lanes.iter().map(|l| l.name.as_str()).collect();
        let lane_at = content.lanes.iter().position(|l| l.id == task.lane_id);
        let lane = widgets::select(&lane_names, lane_at.unwrap_or(0), "Status");
        rows.append(&property(Icon::Half, "Status", &lane));
        let kinds = TaskKind::ALL.map(TaskKind::label);
        let kind = widgets::select(&kinds, position(&TaskKind::ALL, &task.kind), "Type");
        rows.append(&property(Icon::Grid, "Type", &kind));
        let priorities = Priority::ALL.map(Priority::label);
        let priority_at = position(&Priority::ALL, &task.priority);
        let priority = widgets::select(&priorities, priority_at, "Priority");
        rows.append(&property(Icon::Alert, "Priority", &priority));
        // Labels and module can't be changed here yet, so a task without them has no empty row.
        let labels = label_chips(task, &content.labels);
        if !labels.is_empty() {
            rows.append(&property(Icon::Tag, "Labels", &read_only(&labels)));
        }
        let (due_box, due) = due_field(task.due_date.as_deref());
        rows.append(&property(Icon::Calendar, "Due date", &due_box));
        if let Some(module) = module_chip(task, &content.modules) {
            rows.append(&property(Icon::Cube, "Module", &read_only(&[module])));
        }

        rows.append(&label("Notes", "bb-notes-heading"));
        let notes = text_view(&task.notes, "Notes");
        let notes_scroll = gtk::ScrolledWindow::builder()
            .hscrollbar_policy(gtk::PolicyType::Never)
            .min_content_height(120)
            .vexpand(true)
            .child(&notes)
            .build();
        notes_scroll.add_css_class("bb-notes");
        rows.append(&notes_scroll);
        rows.append(&label(&created(task), "bb-created"));
        let body = gtk::ScrolledWindow::builder()
            .hscrollbar_policy(gtk::PolicyType::Never)
            .vexpand(true)
            .child(&rows)
            .build();
        panel.root.append(&body);

        let foot = hbox(8);
        foot.add_css_class("bb-panel-foot");
        let archive = widgets::text_button("Archive", "bb-secondary");
        archive.set_tooltip_text(Some("Take it off the board. It stays in the data file."));
        let app = Rc::clone(self);
        let task_id = task.id.clone();
        archive.connect_clicked(move |_| app.archive_task(&task_id));
        let save = widgets::text_button("Save", "bb-primary");
        foot.append(&archive);
        foot.append(&spacer());
        foot.append(&save);
        panel.root.append(&foot);
        panel.save.replace(Some(save.clone()));

        // Return saves from the fields of one line.
        let keys = gtk::EventControllerKey::new();
        let save_button = save.clone();
        keys.connect_key_pressed(move |_, key, _, _| {
            if matches!(key, gdk::Key::Return | gdk::Key::KP_Enter) {
                save_button.emit_clicked();
                return glib::Propagation::Stop;
            }
            glib::Propagation::Proceed
        });
        title.add_controller(keys);
        let save_button = save.clone();
        due.connect_activate(move |_| save_button.emit_clicked());

        let editor = Editor {
            title,
            lane,
            kind,
            priority,
            due,
            notes,
        };
        let app = Rc::clone(self);
        save.connect_clicked(move |_| app.save_task(&content, &editor));
    }

    fn save_task(self: &Rc<Self>, content: &Content, editor: &Editor) {
        let Some(bridge) = self.bridge_or_error() else {
            return;
        };
        let base = &content.task;
        // A title is one line, also when several were pasted.
        let title = all_text(&editor.title).replace(['\n', '\r'], " ");
        let priority = Priority::ALL
            .get(editor.priority.selected() as usize)
            .copied()
            .unwrap_or(Priority::NoPriority);
        let kind = TaskKind::ALL
            .get(editor.kind.selected() as usize)
            .copied()
            .unwrap_or(TaskKind::Task);
        let lane_id = content
            .lanes
            .get(editor.lane.selected() as usize)
            .map_or(&base.lane_id, |lane| &lane.id);
        let index = self.state.borrow().task_count_in_lane(lane_id) as u32;
        let notes = all_text(&editor.notes);
        let edited = apply_task_edits(base, &title, &notes, priority, kind, &editor.due.text());

        match save_task_changes(bridge, base, &edited, lane_id, index) {
            Ok(_) => {
                self.clear_error();
                // Show the values as they were stored, even if nothing changed.
                self.panel.shown.replace(None);
                self.refresh_from_core();
                if let Some(save) = self.panel.save.borrow().as_ref() {
                    save.grab_focus();
                }
            }
            // The panel stays as it is, so that invalid input can be corrected.
            Err(err) => self.show_bridge_error(&err),
        }
    }

    fn archive_task(self: &Rc<Self>, task_id: &str) {
        let Some(bridge) = self.bridge_or_error() else {
            return;
        };
        match bridge.archive_task(task_id) {
            Ok(_) => {
                self.state.borrow_mut().selected_task_id = None;
                self.clear_error();
                self.refresh_from_core();
            }
            Err(err) => self.show_bridge_error(&err),
        }
    }
}

fn read_only(chips: &[crate::state::Chip]) -> gtk::Box {
    let row = widgets::chip_row(chips);
    row.add_css_class("bb-plain-chips");
    row.set_valign(gtk::Align::Center);
    row
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::bridge::Bridge;

    #[test]
    fn a_card_added_above_leaves_the_open_task_as_it_is() {
        let bridge = Bridge::open("").expect("open in-memory core");
        let project = bridge.create_project("Drafts", None).unwrap();
        let lane = &bridge.lanes(&project.id).unwrap()[0];
        let open = bridge.create_task(&lane.id, "Open", false).unwrap();
        let mut state = BoardState {
            selected_project_id: Some(project.id.clone()),
            selected_task_id: Some(open.id.clone()),
            ..Default::default()
        };
        state.refresh_from(&bridge).unwrap();
        let before = Content::of(&state).unwrap();

        bridge.create_task(&lane.id, "Above", true).unwrap();
        state.refresh_from(&bridge).unwrap();
        assert_ne!(state.selected_task().unwrap().sort_order, open.sort_order);
        let after = Content::of(&state).unwrap();
        assert!(before == after, "the panel would be built again");

        // Saving what was typed meanwhile still works, and the card keeps its new place.
        let base = &before.task;
        let edited = apply_task_edits(base, "Open", "Typed", base.priority, base.kind, "");
        let saved = save_task_changes(&bridge, base, &edited, &base.lane_id, 0).unwrap();
        assert_eq!(saved.notes, "Typed");
        assert_eq!(saved.sort_order, 1);

        state.refresh_from(&bridge).unwrap();
        assert!(before != Content::of(&state).unwrap());
    }
}
