//! The panel of the open task.

use std::cell::RefCell;
use std::rc::Rc;

use gtk::prelude::*;
use gtk::{accessible, gdk, glib};
use gtk4 as gtk;

use crate::bridge::{Label, Lane, Module, Priority, Project, Task, TaskKind};
use crate::history::{self, Now};
use crate::history_tab::{HistoryList, date_and_time};
use crate::icons::{self, Icon};
use crate::state::{
    BoardState, Draft, Settled, apply_task_edits, display_task_id, label_chips, module_chip,
    save_task_changes,
};
use crate::ui::App;
use crate::widgets::{self, hbox, label, spacer, vbox};

pub struct Panel {
    pub root: gtk::Box,
    parts: RefCell<Option<Rc<Parts>>>,
    /// What the next look at the core does to text that is not saved.
    settled: RefCell<Settled>,
}

/// The open task: what its widgets were built from, and those that are needed later. They are
/// built again only when the content changes, and take over what was typed and the open tab.
pub struct Parts {
    pub content: Content,
    /// What the fields are compared with to find the edits.
    base: Task,
    pub history: HistoryList,
    pages: gtk::Stack,
    tabs: gtk::StackSwitcher,
    foot: gtk::Box,
    archive: gtk::Button,
    unsaved_note: gtk::Label,
    save: gtk::Button,
    editor: Editor,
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
    fn draft(&self) -> Draft {
        let (editor, base) = (&self.editor, &self.base);
        let lane = self.content.lanes.get(editor.lane.selected() as usize);
        let kind = TaskKind::ALL.get(editor.kind.selected() as usize);
        let priority = Priority::ALL.get(editor.priority.selected() as usize);
        Draft {
            title: all_text(&editor.title),
            lane_id: lane.map_or(&base.lane_id, |lane| &lane.id).clone(),
            kind: kind.copied().unwrap_or(base.kind),
            priority: priority.copied().unwrap_or(base.priority),
            due: editor.due.text().to_string(),
            notes: all_text(&editor.notes),
        }
    }

    pub fn unsaved(&self) -> Vec<&'static str> {
        self.draft().unsaved(&self.base)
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
        let content = Content::of(&self.state.borrow());
        let settled = self.panel.settled.take();
        let before = self.panel.parts();
        if before.as_ref().map(|parts| &parts.content) != content.as_ref()
            || settled != Settled::Nothing
        {
            self.panel.root.set_visible(content.is_some());
            let parts = content.map(|content| {
                let same = before.filter(|parts| parts.content.task.id == content.task.id);
                self.build_panel(content, same.as_deref(), &settled)
            });
            self.panel.parts.replace(parts);
            if !self.panel.is_open() {
                widgets::clear(&self.panel.root);
            }
        }
        self.show_tab();
        self.update_sidebar_visibility();
    }

    /// Builds the widgets for `content`. `before` are those of the same task until now.
    fn build_panel(
        self: &Rc<Self>,
        content: Content,
        before: Option<&Parts>,
        settled: &Settled,
    ) -> Rc<Parts> {
        let panel = &self.panel;
        let task = &content.task;
        let (mut draft, mut base) = match before {
            Some(parts) => parts.draft().carried_over(&parts.base, task, settled),
            None => (Draft::of(task), task.clone()),
        };
        if !content.lanes.iter().any(|lane| lane.id == draft.lane_id) {
            // The chosen lane was deleted.
            draft.lane_id.clone_from(&task.lane_id);
            base.lane_id.clone_from(&task.lane_id);
        }
        let on_history = before.is_some_and(Parts::on_history);
        widgets::clear(&panel.root);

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
        id.set_can_focus(false);
        top.append(&id);
        panel.root.append(&top);

        let title = text_view(&draft.title, "Title");
        title.add_css_class("bb-title");
        panel.root.append(&growing(&title));

        let rows = vbox(0);
        rows.add_css_class("bb-properties");
        let lane_names: Vec<&str> = content.lanes.iter().map(|l| l.name.as_str()).collect();
        let lane_at = content.lanes.iter().position(|l| l.id == draft.lane_id);
        let lane = widgets::select(&lane_names, lane_at.unwrap_or(0), "Status");
        rows.append(&property(Icon::Half, "Status", &lane));
        let kinds = TaskKind::ALL.map(TaskKind::label);
        let kind = widgets::select(&kinds, position(&TaskKind::ALL, &draft.kind), "Type");
        rows.append(&property(Icon::Grid, "Type", &kind));
        let priorities = Priority::ALL.map(Priority::label);
        let priority_at = position(&Priority::ALL, &draft.priority);
        let priority = widgets::select(&priorities, priority_at, "Priority");
        rows.append(&property(Icon::Alert, "Priority", &priority));
        // Labels and module can't be changed here yet, so a task without them has no empty row.
        let labels = label_chips(task, &content.labels);
        if !labels.is_empty() {
            rows.append(&property(Icon::Tag, "Labels", &read_only(&labels)));
        }
        let (due_box, due) = due_field(&draft.due);
        rows.append(&property(Icon::Calendar, "Due date", &due_box));
        if let Some(module) = module_chip(task, &content.modules) {
            rows.append(&property(Icon::Cube, "Module", &read_only(&[module])));
        }

        rows.append(&label("Notes", "bb-notes-heading"));
        let notes = text_view(&draft.notes, "Notes");
        let notes_scroll = gtk::ScrolledWindow::builder()
            .hscrollbar_policy(gtk::PolicyType::Never)
            .min_content_height(120)
            .vexpand(true)
            .child(&notes)
            .build();
        notes_scroll.add_css_class("bb-notes");
        rows.append(&notes_scroll);
        let created = format!("Created {}", date_and_time(task.created_at));
        rows.append(&label(&created, "bb-created"));
        let body = gtk::ScrolledWindow::builder()
            .hscrollbar_policy(gtk::PolicyType::Never)
            .vexpand(true)
            .child(&rows)
            .build();
        let history = HistoryList::new();
        pages.add_titled(&body, Some(DETAILS), "Details");
        pages.add_titled(&history.root, Some(HISTORY), "History");
        pages.set_visible_child_name(if on_history { HISTORY } else { DETAILS });
        panel.root.append(&pages);
        let mut tab = tabs.first_child();
        while let Some(each) = tab {
            each.set_hexpand(true);
            tab = each.next_sibling();
        }

        let foot = hbox(8);
        foot.add_css_class("bb-panel-foot");
        let archive = widgets::text_button("Archive", "bb-secondary");
        archive.set_tooltip_text(Some("Take it off the board. It stays in the data file."));
        let app = Rc::clone(self);
        let task_id = task.id.clone();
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
                app.save_task();
                return glib::Propagation::Stop;
            }
            glib::Propagation::Proceed
        });
        title.add_controller(keys);
        let app = Rc::clone(self);
        due.connect_activate(move |_| app.save_task());
        let app = Rc::clone(self);
        save.connect_clicked(move |_| app.save_task());
        let app = Rc::clone(self);
        pages.connect_visible_child_notify(move |_| app.show_tab());

        let editor = Editor {
            title,
            lane,
            kind,
            priority,
            due,
            notes,
        };
        let parts = Parts {
            content,
            base,
            history,
            pages,
            tabs,
            foot,
            archive,
            unsaved_note,
            save,
            editor,
        };
        self.connect_history(&parts);
        Rc::new(parts)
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
        let unsaved = parts.unsaved();
        parts.archive.set_visible(!on_history);
        parts.foot.set_visible(!on_history || !unsaved.is_empty());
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

    fn save_task(self: &Rc<Self>) {
        let (Some(bridge), Some(parts)) = (self.bridge_or_error(), self.panel.parts()) else {
            return;
        };
        let (base, draft) = (&parts.base, parts.draft());
        // A title is one line, also when several were pasted.
        let title = draft.title.replace(['\n', '\r'], " ");
        let index = self.state.borrow().task_count_in_lane(&draft.lane_id) as u32;
        let edited = apply_task_edits(
            base,
            &title,
            &draft.notes,
            draft.priority,
            draft.kind,
            &draft.due,
        );

        match save_task_changes(bridge, base, &edited, &draft.lane_id, index) {
            Ok(_) => {
                self.clear_error();
                // Show the values as they were stored, even if nothing changed.
                self.panel.settle(Settled::Everything);
                self.refresh_from_core();
                match self.panel.parts() {
                    Some(parts) if parts.on_history() => parts.focus_tab(),
                    Some(parts) => {
                        parts.save.grab_focus();
                    }
                    None => (),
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
