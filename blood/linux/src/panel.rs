//! The panel of the open task.

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use gtk::prelude::*;
use gtk::{accessible, gdk, glib};
use gtk4 as gtk;

use crate::bridge::{BridgeError, Change, Label, Lane, Module, Priority, Project, Task, TaskKind};
use crate::draft::{self, Draft, Edit, Field, Gone, NotSaved, Settled};
use crate::history::{self, Now};
use crate::history_tab::{HistoryList, date_and_time};
use crate::icons::{self, Icon};
use crate::notice::{Notice, View};
use crate::state::{
    BoardState, Chip, display_task_id, format_bridge_error, label_chips, module_chip,
};
use crate::ui::App;
use crate::widgets::{self, hbox, label, spacer, vbox};

pub struct Panel {
    pub root: gtk::Box,
    parts: RefCell<Option<Rc<Parts>>>,
    /// The unsaved edits of tasks that are not open.
    kept: RefCell<Vec<Kept>>,
    /// What the next look at the core does to text that is not saved.
    settled: RefCell<Settled>,
}

/// The unsaved edits of a task, while the app runs.
#[derive(Clone)]
pub struct Kept {
    /// The task and its project when they were last seen.
    pub content: Content,
    pub edit: Edit,
    /// The task is no longer on its board, or that board is gone.
    task_gone: bool,
    project_gone: bool,
}

impl Kept {
    pub fn is_gone(&self) -> bool {
        self.task_gone || self.project_gone
    }

    pub fn task_id(&self) -> &str {
        &self.content.task.id
    }

    pub fn project_id(&self) -> &str {
        &self.content.project.id
    }

    /// `OB-7 Fix the crash`.
    pub fn task_name(&self) -> String {
        let Content { project, task, .. } = &self.content;
        format!(
            "{} {}",
            display_task_id(&project.key, task.number),
            task.title
        )
    }
}

/// The open task: its widgets, and what they show. They stay as long as the task is open.
pub struct Parts {
    pub content: RefCell<Content>,
    /// For each field the stored value that the edit started from.
    base: RefCell<Draft>,
    gone: RefCell<Option<Gone>>,
    /// A sentence in the notice that needs no decision.
    note: RefCell<Option<String>>,
    /// Why nothing was saved although it was asked for, while there is a conflict.
    refusal: Cell<Option<&'static str>>,
    /// The task's history and the version of the data it was read at.
    changes: RefCell<Option<(u64, Rc<Vec<Change>>)>>,
    /// Set while the fields are filled, which is no typing.
    filling: Cell<bool>,
    /// The fields with edits when the window last looked.
    unsaved: RefCell<Vec<Field>>,
    pub history: HistoryList,
    notice: Notice,
    head: Head,
    pages: gtk::Stack,
    /// Scrolls the Details page.
    body: gtk::ScrolledWindow,
    tabs: gtk::StackSwitcher,
    foot: gtk::Box,
    archive: gtk::Button,
    unsaved_note: gtk::Label,
    save: gtk::Button,
    editor: Editor,
}

/// The widgets that show the task and can't be edited.
struct Head {
    mark: gtk::Box,
    project: gtk::Label,
    id: gtk::Label,
    labels: ChipRow,
    module: ChipRow,
}

/// A property with chips. There is no row without any.
struct ChipRow {
    row: gtk::Box,
    chips: gtk::Box,
    shown: RefCell<Vec<Chip>>,
}

impl ChipRow {
    fn new(icon: Icon, name: &str) -> Self {
        let chips = hbox(0);
        let row = property(icon, name, &chips);
        row.set_visible(false);
        Self {
            row,
            chips,
            shown: RefCell::default(),
        }
    }

    fn show(&self, chips: Vec<Chip>) {
        if *self.shown.borrow() != chips {
            widgets::clear(&self.chips);
            self.chips.append(&read_only(&chips));
            self.row.set_visible(!chips.is_empty());
            self.shown.replace(chips);
        }
    }
}

#[derive(Clone, PartialEq)]
pub struct Content {
    project: Project,
    pub task: Task,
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

    pub fn now(&self) -> Now<'_> {
        Now {
            task: &self.task,
            lanes: &self.lanes,
            labels: &self.labels,
            modules: &self.modules,
        }
    }
}

/// The widgets that hold the edited values.
struct Editor {
    title: gtk::TextView,
    lane: gtk::DropDown,
    /// The lanes in the list of `lane`, by id and name.
    lanes: RefCell<Vec<(String, String)>>,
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
            parts: RefCell::default(),
            kept: RefCell::default(),
            settled: RefCell::default(),
        }
    }

    pub fn is_open(&self) -> bool {
        self.parts.borrow().is_some()
    }

    pub fn parts(&self) -> Option<Rc<Parts>> {
        self.parts.borrow().clone()
    }

    pub fn settle(&self, settled: Settled) {
        self.settled.replace(settled);
    }
}

impl Parts {
    pub fn task_id(&self) -> String {
        self.content.borrow().task.id.clone()
    }

    pub fn is_gone(&self) -> bool {
        self.gone.borrow().is_some()
    }

    /// What the fields hold now.
    pub fn edit(&self) -> Edit {
        let (editor, base) = (&self.editor, self.base.borrow());
        let lanes = editor.lanes.borrow();
        let lane = lanes.get(editor.lane.selected() as usize);
        let kind = TaskKind::ALL.get(editor.kind.selected() as usize);
        let priority = Priority::ALL.get(editor.priority.selected() as usize);
        let draft = Draft {
            title: all_text(&editor.title),
            lane_id: lane.map_or(&base.lane_id, |(id, _)| id).clone(),
            kind: kind.copied().unwrap_or(base.kind),
            priority: priority.copied().unwrap_or(base.priority),
            due: editor.due.text().to_string(),
            notes: all_text(&editor.notes),
        };
        Edit {
            base: base.clone(),
            draft,
        }
    }

    /// Fills in what differs. A field that already holds its value keeps its cursor and its undo.
    fn fill(&self, edit: Edit, lanes: &[Lane]) {
        let editor = &self.editor;
        self.filling.set(true);
        let names: Vec<(String, String)> = lanes
            .iter()
            .map(|lane| (lane.id.clone(), lane.name.clone()))
            .collect();
        if *editor.lanes.borrow() != names {
            let texts: Vec<&str> = lanes.iter().map(|lane| lane.name.as_str()).collect();
            editor.lane.set_model(Some(&gtk::StringList::new(&texts)));
            editor.lanes.replace(names);
        }
        let draft = &edit.draft;
        let lane = lanes.iter().position(|lane| lane.id == draft.lane_id);
        let lane = lane.map_or(gtk::INVALID_LIST_POSITION, |at| at as u32);
        let kind = position(&TaskKind::ALL, &draft.kind) as u32;
        let priority = position(&Priority::ALL, &draft.priority) as u32;
        for (list, wanted) in [
            (&editor.lane, lane),
            (&editor.kind, kind),
            (&editor.priority, priority),
        ] {
            if list.selected() != wanted {
                list.set_selected(wanted);
            }
        }
        if editor.due.text() != draft.due {
            let cursor = editor.due.position();
            editor.due.set_text(&draft.due);
            editor.due.set_position(cursor);
        }
        change_text(&editor.title, &draft.title);
        change_text(&editor.notes, &draft.notes);
        self.base.replace(edit.base);
        self.filling.set(false);
    }

    fn show_content(&self) {
        let (head, content) = (&self.head, self.content.borrow());
        let Content { project, task, .. } = &*content;
        widgets::clear(&head.mark);
        head.mark.append(&widgets::project_mark(project, 14));
        head.project.set_text(&project.name);
        head.id
            .set_text(&display_task_id(&project.key, task.number));
        // Labels and module can't be changed here yet, so a task without them has no empty row.
        head.labels.show(label_chips(task, &content.labels));
        head.module
            .show(module_chip(task, &content.modules).into_iter().collect());
    }

    /// The names of the fields with unsaved edits, as the history has them.
    pub fn unsaved(&self) -> Vec<&'static str> {
        self.edit().unsaved().iter().map(|f| f.name()).collect()
    }

    fn keep(&self) -> Kept {
        Kept {
            content: self.content.borrow().clone(),
            edit: self.edit(),
            task_gone: self.is_gone(),
            project_gone: false,
        }
    }

    /// The notice makes the page below it shorter. While someone types in the notes, their cursor
    /// must not end up out of sight.
    fn keep_cursor_in_view(&self) {
        let notes = &self.editor.notes;
        if !notes.has_focus() {
            return;
        }
        let body = self.body.clone();
        // The new sizes are there after the next frame.
        let first_frame = Cell::new(true);
        notes.add_tick_callback(move |notes, _| {
            if first_frame.replace(false) {
                return glib::ControlFlow::Continue;
            }
            let buffer = notes.buffer();
            let cursor = notes.iter_location(&buffer.iter_at_mark(&buffer.get_insert()));
            let (_, y) = notes.buffer_to_window_coords(
                gtk::TextWindowType::Widget,
                cursor.x(),
                cursor.y() + cursor.height(),
            );
            let foot = gtk::graphene::Point::new(0.0, y as f32);
            if let Some(foot) = notes.compute_point(&body, &foot) {
                let below = f64::from(foot.y()) + 12.0 - f64::from(body.height());
                let at = body.vadjustment();
                if below > 0.0 {
                    at.set_value(at.value() + below);
                }
            }
            glib::ControlFlow::Break
        });
    }

    fn on_history(&self) -> bool {
        self.pages.visible_child_name().as_deref() == Some(HISTORY)
    }

    /// Focus on the tab that is open.
    pub fn focus_tab(&self) {
        let mut next = self.tabs.first_child();
        while let Some(tab) = next {
            next = tab.next_sibling();
            if tab.state_flags().contains(gtk::StateFlags::CHECKED) {
                tab.grab_focus();
            }
        }
    }
}

const DETAILS: &str = "details";
const HISTORY: &str = "history";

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

/// Replaces only the part of the text that differs, so that the cursor stays with its words.
fn change_text(view: &gtk::TextView, text: &str) {
    let now = all_text(view);
    if now == text {
        return;
    }
    let same = |a: &mut dyn Iterator<Item = char>, b: &mut dyn Iterator<Item = char>| {
        a.zip(b).take_while(|(a, b)| a == b).count()
    };
    let (long, new_long) = (now.chars().count(), text.chars().count());
    let start = same(&mut now.chars(), &mut text.chars());
    let end = same(&mut now.chars().rev(), &mut text.chars().rev())
        .min(long - start)
        .min(new_long - start);
    let between: String = text
        .chars()
        .skip(start)
        .take(new_long - start - end)
        .collect();
    let buffer = view.buffer();
    // Undo must not go back to a value that another program has replaced.
    buffer.begin_irreversible_action();
    let mut from = buffer.iter_at_offset(start as i32);
    let mut to = buffer.iter_at_offset((long - end) as i32);
    buffer.delete(&mut from, &mut to);
    buffer.insert(&mut from, &between);
    buffer.end_irreversible_action();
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
fn due_field(date: &str) -> (gtk::Box, gtk::Entry) {
    let entry = widgets::entry("YYYY-MM-DD", "Due date");
    entry.set_text(date);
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

fn position<T: PartialEq>(options: &[T], value: &T) -> usize {
    options.iter().position(|each| each == value).unwrap_or(0)
}

impl App {
    /// Shows the open task, or hides the panel when there is none.
    pub fn render_panel(self: &Rc<Self>) {
        self.follow_kept();
        let settled = self.panel.settled.take();
        let before = self.panel.parts();
        if let Some(parts) = &before {
            // Until the person leaves it, the task is open, also if it was away for a while.
            let id = parts.task_id();
            let mut state = self.state.borrow_mut();
            if state.selected_task_id.is_none() && state.tasks.iter().any(|task| task.id == id) {
                state.selected_task_id = Some(id);
            }
        }
        let content = Content::of(&self.state.borrow());
        match (before, content) {
            (Some(parts), Some(content)) if parts.task_id() == content.task.id => {
                self.follow_task(&parts, content, &settled);
            }
            (_, Some(content)) => {
                let mut kept = self.panel.kept.borrow_mut();
                let at = kept
                    .iter()
                    .position(|k| k.content.task.id == content.task.id);
                let edit = match at {
                    Some(at) => kept.remove(at).edit,
                    None => Edit::of(&content.task),
                };
                drop(kept);
                self.build_panel(content, edit);
            }
            (Some(parts), None) => {
                if parts.edit().unsaved().is_empty() {
                    self.close_panel();
                } else {
                    self.find_out_what_happened(&parts);
                }
            }
            (None, None) => self.close_panel(),
        }
        self.show_tab();
        self.show_notice();
        self.show_kept_notice();
        self.update_sidebar_visibility();
    }

    fn close_panel(&self) {
        self.panel.parts.replace(None);
        self.panel.root.set_visible(false);
        widgets::clear(&self.panel.root);
    }

    /// Brings the open panel in line with the stored task.
    fn follow_task(&self, parts: &Parts, content: Content, settled: &Settled) {
        parts.gone.replace(None);
        if *parts.content.borrow() == content && *settled == Settled::Nothing {
            return;
        }
        let mut edit = parts.edit();
        let lost_lane = edit.drop_lost_lane(&content.lanes, &content.task);
        if lost_lane {
            let before = parts
                .edit()
                .draft
                .shown(Field::Status, &parts.content.borrow().lanes);
            let now = Draft::of(&content.task).shown(Field::Status, &content.lanes);
            parts.note.replace(Some(format!(
                "The lane “{before}” that you chose is gone. Status is “{now}” again."
            )));
        }
        edit.follow(&content.task, settled);
        let head = |content: &Content| {
            let task = &content.task;
            let chips = (
                label_chips(task, &content.labels),
                module_chip(task, &content.modules),
            );
            (content.project.clone(), chips)
        };
        let same_head = head(&parts.content.borrow()) == head(&content);
        parts.fill(edit, &content.lanes);
        parts.content.replace(content);
        if !same_head {
            parts.show_content();
        }
        self.note_unsaved(parts);
    }

    /// Keeps the panel of a task that is no longer on the board, because it has unsaved edits.
    fn find_out_what_happened(&self, parts: &Parts) {
        let content = parts.content.borrow();
        let Content { task, project, .. } = &*content;
        if let Ok(bridge) = &self.bridge
            && let Ok(gone) = Gone::find(bridge, &task.id, &project.id, &project.name)
        {
            // If it is there after all, the board has not been read again yet.
            parts.gone.replace(Some(gone.unwrap_or(Gone::Deleted)));
        }
    }

    /// If the open task's project was away and is back, the board returns to it.
    pub fn go_back_to_project(&self) -> bool {
        let Some(parts) = self.panel.parts().filter(|parts| parts.is_gone()) else {
            return false;
        };
        let id = parts.content.borrow().project.id.clone();
        let mut state = self.state.borrow_mut();
        let back = state.selected_project_id.as_ref() != Some(&id)
            && state.projects.iter().any(|project| project.id == id);
        if back {
            state.selected_project_id = Some(id);
        }
        back
    }

    // Edits of tasks that are not open

    /// Puts the open task's unsaved edits aside. Call it before another task or none is opened.
    pub fn leave_task(&self) {
        let Some(parts) = self.panel.parts.take() else {
            return;
        };
        self.state.borrow_mut().selected_task_id = None;
        let kept = parts.keep();
        if !kept.edit.unsaved().is_empty() {
            self.panel.kept.borrow_mut().push(kept);
        }
    }

    /// Compares the edits that were put aside with the tasks as they are stored now.
    fn follow_kept(&self) {
        let state = self.state.borrow();
        let mut kept = self.panel.kept.borrow_mut();
        kept.retain_mut(|kept| {
            let project_id = kept.content.project.id.as_str();
            if state.selected_project_id.as_deref() != Some(project_id) {
                // Its tasks are not read now.
                kept.project_gone = !state.projects.iter().any(|p| p.id == project_id);
                return true;
            }
            let id = &kept.content.task.id;
            let stored = state.tasks.iter().find(|task| task.id == *id);
            (kept.task_gone, kept.project_gone) = (stored.is_none(), false);
            if let Some(stored) = stored {
                kept.edit.follow(stored, &Settled::Nothing);
            }
            !kept.edit.unsaved().is_empty()
        });
    }

    /// The tasks with unsaved edits, the open one included.
    pub fn unsaved_tasks(&self) -> Vec<String> {
        let kept = self.panel.kept.borrow();
        let mut ids: Vec<String> = kept.iter().map(|k| k.content.task.id.clone()).collect();
        if let Some(parts) = self.panel.parts()
            && !parts.unsaved.borrow().is_empty()
        {
            ids.push(parts.task_id());
        }
        ids
    }

    /// Everything unsaved in tasks. The open one is the first.
    pub fn unsaved_edits(&self) -> Vec<Kept> {
        let open = self.panel.parts().map(|parts| parts.keep());
        let open = open.filter(|kept| !kept.edit.unsaved().is_empty());
        open.into_iter()
            .chain(self.panel.kept.borrow().iter().cloned())
            .collect()
    }

    pub fn forget_edits(&self, task_id: &str) {
        let mut kept = self.panel.kept.borrow_mut();
        kept.retain(|kept| kept.content.task.id != task_id);
    }

    /// Opens a task that is no longer on the board, to show what was typed into it.
    pub fn open_gone_task(self: &Rc<Self>, task_id: &str) {
        self.leave_task();
        let mut kept = self.panel.kept.borrow_mut();
        let Some(at) = kept.iter().position(|k| k.content.task.id == task_id) else {
            return;
        };
        let Kept { content, edit, .. } = kept.remove(at);
        drop(kept);
        self.build_panel(content, edit);
        if let Some(parts) = self.panel.parts() {
            parts.gone.replace(Some(Gone::Deleted));
        }
        // This finds out what really happened to it.
        self.refresh();
    }

    // The panel's widgets

    fn build_panel(self: &Rc<Self>, content: Content, mut edit: Edit) {
        let panel = &self.panel;
        widgets::clear(&panel.root);
        panel.root.set_visible(true);

        let pages = gtk::Stack::new();
        let tabs = gtk::StackSwitcher::builder().stack(&pages).build();
        tabs.add_css_class("bb-tabs");
        tabs.set_hexpand(true);
        tabs.update_property(&[accessible::Property::Label("Task")]);
        let tab_row = hbox(8);
        tab_row.append(&tabs);
        let close = widgets::icon_button(Icon::Close, "Close the panel");
        let app = Rc::clone(self);
        close.connect_clicked(move |_| app.close_task());
        tab_row.append(&close);
        panel.root.append(&tab_row);

        let top = hbox(8);
        top.add_css_class("bb-panel-top");
        let mark = hbox(0);
        mark.set_valign(gtk::Align::Center);
        top.append(&mark);
        let project = label("", "bb-crumb");
        // The panel is as wide as its parts want to be, so a long name must not want too much.
        project.set_max_width_chars(28);
        top.append(&project);
        top.append(&icons::sized_icon(Icon::Next, 12));
        let id = label("", "bb-crumb");
        id.set_ellipsize(gtk::pango::EllipsizeMode::None);
        id.set_selectable(true);
        id.set_can_focus(false);
        top.append(&id);
        panel.root.append(&top);

        let stored = Draft::of(&content.task);
        let title = text_view(&stored.title, "Title");
        title.add_css_class("bb-title");
        panel.root.append(&growing(&title));
        let notice = Notice::new();
        panel.root.append(&notice.root);

        let rows = vbox(0);
        rows.add_css_class("bb-properties");
        let lane = widgets::select(&[], 0, "Status");
        rows.append(&property(Icon::Half, "Status", &lane));
        let kinds = TaskKind::ALL.map(TaskKind::label);
        let kind = widgets::select(&kinds, position(&TaskKind::ALL, &stored.kind), "Type");
        rows.append(&property(Icon::Grid, "Type", &kind));
        let priorities = Priority::ALL.map(Priority::label);
        let priority_at = position(&Priority::ALL, &stored.priority);
        let priority = widgets::select(&priorities, priority_at, "Priority");
        rows.append(&property(Icon::Alert, "Priority", &priority));
        let labels = ChipRow::new(Icon::Tag, "Labels");
        rows.append(&labels.row);
        let (due_box, due) = due_field(&stored.due);
        rows.append(&property(Icon::Calendar, "Due date", &due_box));
        let module = ChipRow::new(Icon::Cube, "Module");
        rows.append(&module.row);

        rows.append(&label("Notes", "bb-notes-heading"));
        let notes = text_view(&stored.notes, "Notes");
        let notes_scroll = gtk::ScrolledWindow::builder()
            .hscrollbar_policy(gtk::PolicyType::Never)
            .min_content_height(120)
            .vexpand(true)
            .child(&notes)
            .build();
        notes_scroll.add_css_class("bb-notes");
        rows.append(&notes_scroll);
        let created = format!("Created {}", date_and_time(content.task.created_at));
        rows.append(&label(&created, "bb-created"));
        let body = gtk::ScrolledWindow::builder()
            .hscrollbar_policy(gtk::PolicyType::Never)
            .vexpand(true)
            .child(&rows)
            .build();
        let history = HistoryList::new();
        pages.add_titled(&body, Some(DETAILS), "Details");
        pages.add_titled(&history.root, Some(HISTORY), "History");
        panel.root.append(&pages);
        for tab in widgets::children(&tabs) {
            tab.set_hexpand(true);
        }

        let foot = hbox(8);
        foot.add_css_class("bb-panel-foot");
        let archive = widgets::text_button("Archive", "bb-secondary");
        archive.set_tooltip_text(Some("Take it off the board. It stays in the data file."));
        let app = Rc::clone(self);
        let task_id = content.task.id.clone();
        archive.connect_clicked(move |_| app.archive_task(&task_id));
        let unsaved_note = widgets::paragraph("", "bb-unsaved");
        unsaved_note.set_max_width_chars(1);
        unsaved_note.set_hexpand(true);
        let save = widgets::text_button("Save", "bb-primary");
        foot.append(&archive);
        foot.append(&unsaved_note);
        foot.append(&save);
        panel.root.append(&foot);

        // Return saves from the fields of one line.
        let keys = gtk::EventControllerKey::new();
        let app = Rc::clone(self);
        keys.connect_key_pressed(move |_, key, _, _| {
            if matches!(key, gdk::Key::Return | gdk::Key::KP_Enter) {
                app.save_and_focus();
                return glib::Propagation::Stop;
            }
            glib::Propagation::Proceed
        });
        title.add_controller(keys);
        let app = Rc::clone(self);
        due.connect_activate(move |_| app.save_and_focus());
        let app = Rc::clone(self);
        save.connect_clicked(move |_| app.save_and_focus());
        let app = Rc::clone(self);
        pages.connect_visible_child_notify(move |_| app.show_tab());

        let app = Rc::clone(self);
        title.buffer().connect_changed(move |_| app.edited());
        let app = Rc::clone(self);
        notes.buffer().connect_changed(move |_| app.edited());
        let app = Rc::clone(self);
        due.connect_changed(move |_| app.edited());
        for list in [&lane, &kind, &priority] {
            let app = Rc::clone(self);
            list.connect_selected_notify(move |_| app.edited());
        }

        let app = Rc::clone(self);
        notice.keep.connect_clicked(move |_| app.keep_mine());
        let app = Rc::clone(self);
        notice.yield_to.connect_clicked(move |_| app.use_theirs());
        let app = Rc::clone(self);
        notice.copy.connect_clicked(move |_| app.copy_edits());
        let app = Rc::clone(self);
        notice.discard.connect_clicked(move |_| app.discard_edits());
        let app = Rc::clone(self);
        notice.dismiss.connect_clicked(move |_| app.dismiss_note());

        let lost_lane = edit.drop_lost_lane(&content.lanes, &content.task);
        let note = lost_lane.then(|| {
            let now = stored.shown(Field::Status, &content.lanes);
            format!("The lane that you chose is gone. Status is “{now}” again.")
        });
        edit.follow(&content.task, &Settled::Nothing);
        let parts = Rc::new(Parts {
            base: RefCell::new(stored),
            gone: RefCell::new(None),
            note: RefCell::new(note),
            refusal: Cell::new(None),
            changes: RefCell::new(None),
            filling: Cell::new(false),
            unsaved: RefCell::new(edit.unsaved()),
            history,
            notice,
            head: Head {
                mark,
                project,
                id,
                labels,
                module,
            },
            pages,
            body,
            tabs,
            foot,
            archive,
            unsaved_note,
            save,
            editor: Editor {
                title,
                lane,
                lanes: RefCell::default(),
                kind,
                priority,
                due,
                notes,
            },
            content: RefCell::new(content),
        });
        parts.fill(edit, &parts.content.borrow().lanes);
        parts.show_content();
        self.connect_history(&parts);
        panel.parts.replace(Some(parts));
    }

    /// Brings the parts around the two pages in line with the one that is open.
    fn show_tab(self: &Rc<Self>) {
        let Some(parts) = self.panel.parts() else {
            return;
        };
        let on_history = parts.on_history();
        // The title belongs to both pages, but it is edited in Details.
        let title = &parts.editor.title;
        title.set_editable(!on_history);
        title.set_can_focus(!on_history);
        title.set_can_target(!on_history);
        let (unsaved, gone) = (parts.unsaved(), parts.is_gone());
        parts.archive.set_visible(!on_history);
        parts
            .foot
            .set_visible(!gone && (!on_history || !unsaved.is_empty()));
        let names: Vec<String> = unsaved
            .iter()
            .map(|name| history::field_name(name))
            .collect();
        parts.unsaved_note.set_text(&if on_history {
            format!("Not saved yet: {}", names.join(", "))
        } else {
            String::new()
        });
        if on_history {
            self.update_history(&parts);
        }
    }

    // Editing

    /// Something was typed or chosen in the open task.
    fn edited(self: &Rc<Self>) {
        let Some(parts) = self.panel.parts().filter(|parts| !parts.filling.get()) else {
            return;
        };
        if self.note_unsaved(&parts) {
            self.render_board();
        }
        self.show_notice();
    }

    /// Returns whether the task's card has to change.
    fn note_unsaved(&self, parts: &Parts) -> bool {
        let unsaved = parts.edit().unsaved();
        let before = parts.unsaved.replace(unsaved);
        before.is_empty() != parts.unsaved.borrow().is_empty()
    }

    /// Shows a conflict as soon as there is one, and takes it away when the values are equal.
    fn show_notice(&self) {
        let Some(parts) = self.panel.parts() else {
            return;
        };
        let view = self.notice_view(&parts);
        let height = parts.notice.root.measure(gtk::Orientation::Vertical, -1).1;
        if let Some(news) = parts.notice.show(view) {
            self.announce(&news);
        }
        if parts.notice.root.measure(gtk::Orientation::Vertical, -1).1 != height {
            parts.keep_cursor_in_view();
        }
    }

    fn notice_view(&self, parts: &Parts) -> Option<View> {
        if let Some(gone) = &*parts.gone.borrow() {
            return Some(View::Gone(gone.sentence()));
        }
        let (edit, content) = (parts.edit(), parts.content.borrow());
        let conflicts = edit.conflicts(&content.task);
        if conflicts.is_empty() {
            parts.refusal.set(None);
            return parts.note.borrow().clone().map(View::Note);
        }
        // Without the history the names are missing, but not the values.
        let changes = self.task_changes(parts).unwrap_or_default();
        let to_save = edit.over(&content.task).unsaved();
        let clashes = draft::clashes(&edit, &content.task, &content.lanes, &changes);
        Some(View::Conflict {
            sentence: draft::conflict_sentence(&clashes, parts.refusal.get()),
            clashes,
            keep: draft::keep_mine_text(&to_save),
            yield_to: draft::use_theirs_text(&to_save, &conflicts),
        })
    }

    /// The history of the open task, read once for each version of the data.
    pub fn task_changes(&self, parts: &Parts) -> Result<Rc<Vec<Change>>, BridgeError> {
        let version = self.state.borrow().data_version;
        if let Some((read_at, changes)) = &*parts.changes.borrow()
            && *read_at == version
        {
            return Ok(Rc::clone(changes));
        }
        let bridge = self.bridge.as_ref().map_err(Clone::clone)?;
        let changes = Rc::new(bridge.task_history(&parts.task_id())?);
        parts.changes.replace(Some((version, Rc::clone(&changes))));
        Ok(changes)
    }

    /// Says in the notice why nothing was saved.
    fn refuse(&self, parts: &Parts, why: &'static str) {
        parts.refusal.set(Some(why));
        self.show_notice();
        self.announce(why);
    }

    pub fn announce(&self, text: &str) {
        self.window
            .announce(text, gtk::AccessibleAnnouncementPriority::Medium);
    }

    fn dismiss_note(&self) {
        if let Some(parts) = self.panel.parts() {
            parts.note.replace(None);
            self.show_notice();
            self.focus_foot();
        }
    }

    /// Focus on Save, or on the open tab if the History tab is shown.
    fn focus_foot(&self) {
        match self.panel.parts() {
            Some(parts) if parts.on_history() => parts.focus_tab(),
            Some(parts) => {
                parts.save.grab_focus();
            }
            None => (),
        }
    }

    fn save_and_focus(self: &Rc<Self>) {
        if self.save_task() {
            self.focus_foot();
        }
    }

    /// Saves the open task. Returns false if something is still unsaved, and shows why.
    pub fn save_task(self: &Rc<Self>) -> bool {
        let Some(parts) = self.panel.parts() else {
            return true;
        };
        if parts.is_gone() {
            return false;
        }
        let edit = parts.edit();
        let conflicts = edit.conflicts(&parts.content.borrow().task);
        if !conflicts.is_empty() {
            self.refuse(
                &parts,
                "Nothing was saved. Choose “Keep mine” or “Use theirs” first.",
            );
            return false;
        }
        self.save_edit(&parts, &edit)
    }

    fn save_edit(self: &Rc<Self>, parts: &Parts, edit: &Edit) -> bool {
        let Some(bridge) = self.bridge_or_error() else {
            return false;
        };
        let refused = match draft::save(bridge, &parts.task_id(), edit) {
            Ok(saved) => {
                self.clear_error();
                parts.note.replace(None);
                self.state.borrow_mut().adopt(saved);
                // Show the values as they were stored, even if nothing changed.
                self.panel.settle(Settled::Everything);
                self.refresh();
                return true;
            }
            Err(refused) => refused,
        };
        // The panel stays as it is, so that the input can be corrected, or shows the conflict.
        match refused {
            NotSaved::Changed(now) => {
                self.clear_error();
                self.state.borrow_mut().adopt(*now);
                self.refresh();
                let Some(parts) = self.panel.parts().filter(|parts| !parts.is_gone()) else {
                    return false;
                };
                if parts
                    .edit()
                    .conflicts(&parts.content.borrow().task)
                    .is_empty()
                {
                    self.set_error("The task changed at the same moment. Save again.");
                } else {
                    self.refuse(&parts, "Nothing was saved.");
                }
            }
            NotSaved::Failed(err) => {
                let message = format_bridge_error(&err);
                self.refresh();
                self.set_error(message);
            }
        }
        false
    }

    /// Saves all edits of the open task over the stored values in the notice, but not over later
    /// ones.
    fn keep_mine(self: &Rc<Self>) {
        let Some(parts) = self.panel.parts() else {
            return;
        };
        if !parts.notice.was_seen() {
            let why = "Nothing was saved: the stored value has just changed again.";
            self.refuse(&parts, why);
            return;
        }
        let edit = parts.edit().over(&parts.content.borrow().task);
        if self.save_edit(&parts, &edit) {
            self.focus_foot();
        }
    }

    fn use_theirs(self: &Rc<Self>) {
        let Some(parts) = self.panel.parts() else {
            return;
        };
        let mut edit = parts.edit();
        edit.yield_to(&parts.content.borrow().task);
        parts.fill(edit, &parts.content.borrow().lanes);
        self.clear_error();
        self.note_unsaved(&parts);
        self.render_board();
        self.show_tab();
        self.show_notice();
        self.focus_foot();
    }

    fn copy_edits(&self) {
        if let Some(parts) = self.panel.parts() {
            let text = parts.edit().to_text(&parts.content.borrow().lanes);
            self.window.clipboard().set_text(&text);
            self.announce("Copied");
        }
    }

    fn discard_edits(self: &Rc<Self>) {
        self.panel.parts.replace(None);
        self.state.borrow_mut().selected_task_id = None;
        self.refresh();
    }

    fn archive_task(self: &Rc<Self>, task_id: &str) {
        let Some(bridge) = self.bridge_or_error() else {
            return;
        };
        match bridge.archive_task(task_id) {
            Ok(_) => {
                self.clear_error();
                // Unsaved edits stay open.
                self.refresh();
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
        assert!(before == after, "the panel would be filled again");

        // Saving what was typed meanwhile still works, and the card keeps its new place.
        let mut edit = Edit::of(&before.task);
        edit.draft.notes = "Typed".to_string();
        let saved = draft::save(&bridge, &open.id, &edit).unwrap();
        assert_eq!(saved.notes, "Typed");
        assert_eq!(saved.sort_order, 1);

        state.refresh_from(&bridge).unwrap();
        assert!(before != Content::of(&state).unwrap());
    }
}
