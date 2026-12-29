//! The sidebar: the brand, the way to a new work item, and the switcher between projects.

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use gtk::glib;
use gtk::prelude::*;
use gtk4 as gtk;

use crate::bridge::{Bridge, Project};
use crate::icons::{self, Icon};
use crate::state::switcher;
use crate::ui::App;
use crate::widgets::{self, hbox, label, spacer, vbox};

/// The projects, the current one, and the first one shown.
type Shown = (Vec<Project>, Option<usize>, usize);

pub struct Sidebar {
    pub root: gtk::Box,
    new_task: gtk::Button,
    search: gtk::Button,
    here: gtk::Box,
    /// The projects shown and the arrows beside them.
    projects: gtk::Box,
    /// What `projects` shows.
    shown: RefCell<Option<Shown>>,
    /// The first project shown when there are too many for one row.
    start: Cell<usize>,
    new_project: gtk::MenuButton,
    name: gtk::Entry,
    key_preview: gtk::Label,
    /// Set while the key for a name is being looked up.
    asking_key: Cell<bool>,
    create: gtk::Button,
    sign: gtk::Label,
}

impl Sidebar {
    pub fn new() -> Self {
        let root = vbox(0);
        root.add_css_class("bb-sidebar");
        // Not the wish of a row inside to be wide.
        root.set_hexpand(false);

        let brand = hbox(7);
        brand.add_css_class("bb-brand");
        brand.append(&icons::mark(20));
        brand.append(&label("Bloody Board", "bb-wordmark"));
        root.append(&brand);

        let new_task = gtk::Button::new();
        new_task.add_css_class("bb-nav");
        let row = nav_row(Icon::Compose, "New work item");
        row.append(&label("Ctrl N", "bb-shortcut"));
        new_task.set_child(Some(&row));
        root.append(&new_task);

        let search = gtk::Button::new();
        search.add_css_class("bb-nav");
        let row = nav_row(Icon::Search, "Search");
        row.append(&label("Ctrl K", "bb-shortcut"));
        search.set_child(Some(&row));
        root.append(&search);

        // The page that is open, and so far the only one: a sign, not a button.
        let here = nav_row(Icon::Layers, "Work items");
        here.add_css_class("bb-nav");
        here.add_css_class("bb-here");
        root.append(&here);

        let fill = vbox(0);
        fill.set_vexpand(true);
        root.append(&fill);

        let form = widgets::form("New project");
        let name = widgets::entry("Project name", "Project name");
        form.append(&name);
        let foot = hbox(8);
        let key_preview = label("", "bb-key-preview");
        key_preview.set_hexpand(true);
        let create = widgets::text_button("Create", "bb-primary");
        foot.append(&key_preview);
        foot.append(&create);
        form.append(&foot);
        let sign = widgets::sign();
        form.append(&sign);
        let new_project =
            widgets::popover_button(&icons::icon(Icon::Plus), "bb-icon-button", &form);
        new_project.set_direction(gtk::ArrowType::Up);
        icons::name_control(&new_project, "New project");

        let switcher = hbox(0);
        switcher.add_css_class("bb-switcher");
        let projects = hbox(0);
        projects.set_hexpand(false);
        switcher.append(&projects);
        switcher.append(&spacer());
        switcher.append(&new_project);
        root.append(&switcher);

        Self {
            root,
            new_task,
            search,
            here,
            projects,
            shown: RefCell::default(),
            start: Cell::new(0),
            new_project,
            name,
            key_preview,
            asking_key: Cell::new(false),
            create,
            sign,
        }
    }
}

fn nav_row(icon: Icon, text: &str) -> gtk::Box {
    let row = hbox(10);
    row.append(&icons::icon(icon));
    let text = label(text, "bb-nav-text");
    text.set_hexpand(true);
    row.append(&text);
    row
}

impl App {
    pub fn connect_sidebar(self: &Rc<Self>) {
        let app = Rc::clone(self);
        self.sidebar
            .new_task
            .connect_clicked(move |_| app.open_task_form());
        let app = Rc::clone(self);
        self.sidebar
            .search
            .connect_clicked(move |_| app.open_search());
        let app = Rc::clone(self);
        self.sidebar
            .name
            .connect_changed(move |_| app.update_project_key_preview());
        let app = Rc::clone(self);
        self.sidebar
            .name
            .connect_activate(move |_| app.handle_create_project());
        let app = Rc::clone(self);
        self.sidebar
            .create
            .connect_clicked(move |_| app.handle_create_project());
    }

    pub fn open_project_form(&self) {
        self.sidebar.new_project.popup();
    }

    pub fn render_sidebar(self: &Rc<Self>) {
        let bar = &self.sidebar;
        let state = self.state.borrow();
        let (projects, current) = (&state.projects, state.active_project_index());
        bar.new_task.set_sensitive(current.is_some());
        bar.here.set_visible(current.is_some());
        bar.new_project
            .set_sensitive(self.usable.get() == Some(true));

        let arrows = switcher::has_arrows(projects.len());
        let shows = (projects.clone(), current, bar.start.get());
        if bar.shown.borrow().as_ref() == Some(&shows) {
            return;
        }
        let focused = widgets::children(&bar.projects).find(|each| each.has_focus());
        let focused = focused.map(|button| button.widget_name());
        widgets::clear(&bar.projects);
        let shown = switcher::shown(projects.len(), bar.start.get());
        bar.start.set(shown.start);
        if arrows {
            let back = self.switcher_arrow(Icon::Back, "Previous projects", shown.start > 0);
            let to = shown.start.saturating_sub(switcher::PAGE);
            self.connect_arrow(&back, to, current.is_some_and(|at| at < shown.start));
            bar.projects.append(&back);
        }
        for index in shown.clone() {
            let selected = current == Some(index);
            let button = self.project_button(&projects[index], index, selected);
            bar.projects.append(&button);
        }
        if arrows {
            let more = shown.end < projects.len();
            let next = self.switcher_arrow(Icon::Next, "Next projects", more);
            self.connect_arrow(&next, shown.end, current.is_some_and(|at| at >= shown.end));
            bar.projects.append(&next);
        }
        if let Some(name) = focused {
            // On the same button as before, or on the current project if that one is gone.
            let buttons: Vec<gtk::Widget> = widgets::children(&bar.projects).collect();
            let same = buttons.iter().find(|button| button.widget_name() == name);
            let current = buttons.iter().find(|b| b.has_css_class("bb-selected"));
            if let Some(button) = same.or(current) {
                button.grab_focus();
            }
        }
        let start = shown.start;
        bar.shown.replace(Some((projects.clone(), current, start)));
    }

    fn switcher_arrow(&self, icon: Icon, name: &str, enabled: bool) -> gtk::Button {
        let arrow = widgets::icon_button(icon, name);
        arrow.set_sensitive(enabled);
        arrow.set_widget_name(name);
        arrow
    }

    /// `leads`: the current project is somewhere in this arrow's direction.
    fn connect_arrow(self: &Rc<Self>, arrow: &gtk::Button, to: usize, leads: bool) {
        if leads {
            arrow.add_css_class("bb-leads");
        }
        let app = Rc::clone(self);
        arrow.connect_clicked(move |_| {
            let shown_start = app.sidebar.start.replace(to);
            app.render_sidebar();
            // The focus stays on the arrow, or goes to the other one at the end of the row.
            let projects = &app.sidebar.projects;
            let ends = [projects.first_child(), projects.last_child()];
            let (same, other) = if to < shown_start {
                (&ends[0], &ends[1])
            } else {
                (&ends[1], &ends[0])
            };
            if !same.as_ref().is_some_and(|arrow| arrow.grab_focus())
                && let Some(other) = other
            {
                other.grab_focus();
            }
        });
    }

    fn project_button(
        self: &Rc<Self>,
        project: &Project,
        index: usize,
        selected: bool,
    ) -> gtk::Button {
        let button = gtk::Button::new();
        button.add_css_class("bb-project");
        button.set_widget_name(&project.id);
        if selected {
            button.add_css_class("bb-selected");
            button.set_child(Some(&widgets::project_mark(project, 16)));
        } else {
            button.set_child(Some(&widgets::initial_tile(project)));
        }
        let shortcut = if index < 9 {
            format!(" (Alt {})", index + 1)
        } else {
            String::new()
        };
        let current = if selected { ", current project" } else { "" };
        icons::name_control(&button, &format!("{}{shortcut}{current}", project.name));
        let app = Rc::clone(self);
        let id = project.id.clone();
        button.connect_clicked(move |_| app.open_project(&id));
        button
    }

    /// Opens the project with this position, counted from 0, and moves the switcher to it.
    pub fn open_project_at(self: &Rc<Self>, index: usize) {
        let (id, count) = {
            let state = self.state.borrow();
            let Some(project) = state.projects.get(index) else {
                return;
            };
            (project.id.clone(), state.projects.len())
        };
        let start = &self.sidebar.start;
        start.set(switcher::reveal(count, start.get(), index));
        self.open_project(&id);
    }

    pub fn update_project_key_preview(self: &Rc<Self>) {
        let bar = &self.sidebar;
        if bar.name.text().trim().is_empty() {
            bar.key_preview.set_text("Key: auto");
            return;
        }
        if bar.asking_key.replace(true) {
            return;
        }
        let app = Rc::clone(self);
        glib::spawn_future_local(async move {
            let bar = &app.sidebar;
            loop {
                let name = bar.name.text().to_string();
                let sent = name.clone();
                let key = app.core.read(move |b| b.suggest_project_key(&sent)).await;
                if bar.name.text() == name {
                    let shown = match key {
                        _ if name.trim().is_empty() => "Key: auto".to_string(),
                        Ok(key) => format!("Key: {key}"),
                        Err(_) => "Key: —".to_string(),
                    };
                    bar.key_preview.set_text(&shown);
                    break;
                }
            }
            bar.asking_key.set(false);
        });
    }

    fn handle_create_project(self: &Rc<Self>) {
        let app = Rc::clone(self);
        glib::spawn_future_local(async move {
            let bar = &app.sidebar;
            let form = (&bar.name, &bar.new_project, &bar.sign);
            let create = |b: &Bridge, name: &str| b.create_project(name, None);
            let Some((project, waited)) = app.create_named("New project", form, create).await
            else {
                return;
            };
            if !waited {
                // The person has gone on with something else.
                return app.refresh();
            }
            app.leave_task();
            app.watch.want_project(&project.id);
            app.refreshed().await;
            app.reveal_in_switcher();
        });
    }

    /// Moves the switcher to the project that is shown.
    pub fn reveal_in_switcher(self: &Rc<Self>) {
        let (index, count) = {
            let state = self.state.borrow();
            (state.active_project_index(), state.projects.len())
        };
        if let Some(index) = index {
            let start = &self.sidebar.start;
            start.set(switcher::reveal(count, start.get(), index));
            self.render_sidebar();
        }
    }
}
