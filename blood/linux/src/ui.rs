use std::cell::RefCell;
use std::f64::consts::PI;
use std::rc::Rc;

use gtk::prelude::*;
use gtk4 as gtk;

use crate::bridge::{Bridge, BridgeError, Priority, TaskKind, TaskStatus};
use crate::state::{
    BoardState, apply_task_edits, display_task_id, format_bridge_error, format_project_header,
    format_version_stamp, is_task_done, lane_status_css_class, save_task_changes,
    task_badge_chips,
};

const APP_CSS: &str = include_str!("style.css");

pub struct App {
    bridge: Result<Bridge, BridgeError>,
    abi_version: u32,
    state: RefCell<BoardState>,

    // Header and error banner
    project_header_box: gtk::Box,
    project_key_stamp: gtk::Label,
    project_name_label: gtk::Label,
    status_label: gtk::Label,
    error_banner: gtk::Box,
    error_label: gtk::Label,

    // Sidebar widgets
    projects_list: gtk::Box,
    new_project_entry: gtk::Entry,
    key_preview_label: gtk::Label,

    // Center pane widgets
    empty_state: gtk::Box,
    board_shell: gtk::Box,
    new_lane_entry: gtk::Entry,
    new_lane_status: gtk::DropDown,
    lanes_container: gtk::Box,

    // Right task detail pane
    detail_pane: gtk::Box,
}

pub fn build_window(
    application: &gtk::Application,
    bridge: Result<Bridge, BridgeError>,
) -> gtk::ApplicationWindow {
    install_css();

    let window = gtk::ApplicationWindow::builder()
        .application(application)
        .title("Bloody Board")
        .default_width(1240)
        .default_height(780)
        .build();
    window.add_css_class("bb-window");

    let root = gtk::Box::new(gtk::Orientation::Vertical, 0);

    // Header / status bar
    let header = gtk::Box::new(gtk::Orientation::Horizontal, 12);
    header.add_css_class("bb-header");

    let brand_box = gtk::Box::new(gtk::Orientation::Horizontal, 8);
    brand_box.set_valign(gtk::Align::Center);
    let drop_mark = build_blood_drop_mark(14, 18);
    let app_title = gtk::Label::new(Some("BLOODY BOARD"));
    app_title.add_css_class("bb-wordmark");
    brand_box.append(&drop_mark);
    brand_box.append(&app_title);
    header.append(&brand_box);

    let sep = gtk::Separator::new(gtk::Orientation::Vertical);
    sep.add_css_class("bb-vsep");
    header.append(&sep);

    let project_header_box = gtk::Box::new(gtk::Orientation::Horizontal, 8);
    project_header_box.set_hexpand(true);
    project_header_box.set_valign(gtk::Align::Center);

    let project_key_stamp = gtk::Label::new(None);
    project_key_stamp.add_css_class("bb-key-stamp");
    project_key_stamp.set_visible(false);

    let project_name_label = gtk::Label::new(Some("No project selected"));
    project_name_label.set_xalign(0.0);
    project_name_label.set_hexpand(true);
    project_name_label.set_ellipsize(gtk::pango::EllipsizeMode::End);
    project_name_label.add_css_class("bb-project-title");
    project_name_label.add_css_class("bb-dim");

    project_header_box.append(&project_key_stamp);
    project_header_box.append(&project_name_label);
    header.append(&project_header_box);

    let abi_version = Bridge::abi_version();
    let status_label = gtk::Label::new(Some(&format_version_stamp(
        env!("BLOODY_BOARD_VERSION"),
        abi_version,
        env!("BLOOD_BUILD"),
    )));
    status_label.add_css_class("bb-version");
    status_label.set_selectable(false);
    status_label.set_valign(gtk::Align::Center);
    status_label.set_tooltip_text(Some(&format!("Core ABI {abi_version} · data v0")));
    header.append(&status_label);
    root.append(&header);

    // Dismissible error banner
    let error_banner = gtk::Box::new(gtk::Orientation::Horizontal, 10);
    error_banner.add_css_class("bb-error-banner");
    error_banner.set_visible(false);

    let error_tag = gtk::Label::new(Some("ERROR"));
    error_tag.add_css_class("bb-error-tag");
    error_tag.set_valign(gtk::Align::Center);

    let error_label = gtk::Label::new(None);
    error_label.set_xalign(0.0);
    error_label.set_wrap(true);
    error_label.set_hexpand(true);
    error_label.add_css_class("bb-error-text");

    let dismiss_error_btn = gtk::Button::with_label("Dismiss");
    dismiss_error_btn.add_css_class("bb-btn-error-dismiss");
    dismiss_error_btn.set_valign(gtk::Align::Center);

    error_banner.append(&error_tag);
    error_banner.append(&error_label);
    error_banner.append(&dismiss_error_btn);
    root.append(&error_banner);

    // Main 3-pane body (resizable Projects sidebar + center board + right detail pane)
    let paned = gtk::Paned::new(gtk::Orientation::Horizontal);
    paned.add_css_class("bb-paned");
    paned.set_vexpand(true);
    paned.set_hexpand(true);
    paned.set_wide_handle(true);
    paned.set_position(220);

    // Left sidebar: Projects + inline New Project composer
    let sidebar = gtk::Box::new(gtk::Orientation::Vertical, 8);
    sidebar.add_css_class("bb-sidebar");
    sidebar.set_width_request(170);
    sidebar.set_hexpand(false);

    let sidebar_title = gtk::Label::new(Some("PROJECTS"));
    sidebar_title.set_xalign(0.0);
    sidebar_title.add_css_class("bb-eyebrow");
    sidebar.append(&sidebar_title);

    let projects_list = gtk::Box::new(gtk::Orientation::Vertical, 4);
    let projects_scroll = gtk::ScrolledWindow::builder()
        .hscrollbar_policy(gtk::PolicyType::Never)
        .vexpand(true)
        .child(&projects_list)
        .build();
    sidebar.append(&projects_scroll);

    let sidebar_sep = gtk::Separator::new(gtk::Orientation::Horizontal);
    sidebar_sep.add_css_class("bb-hsep");
    sidebar.append(&sidebar_sep);

    let composer_title = gtk::Label::new(Some("NEW PROJECT"));
    composer_title.set_xalign(0.0);
    composer_title.add_css_class("bb-eyebrow");
    sidebar.append(&composer_title);

    let new_project_entry = gtk::Entry::builder()
        .placeholder_text("Project name…")
        .width_chars(10)
        .build();
    sidebar.append(&new_project_entry);

    let composer_footer = gtk::Box::new(gtk::Orientation::Horizontal, 8);
    let key_preview_label = gtk::Label::new(Some("Key: auto"));
    key_preview_label.set_xalign(0.0);
    key_preview_label.set_hexpand(true);
    key_preview_label.set_ellipsize(gtk::pango::EllipsizeMode::End);
    key_preview_label.add_css_class("bb-key-preview");
    let create_project_btn = gtk::Button::with_label("Create");
    create_project_btn.add_css_class("bb-btn-primary");
    composer_footer.append(&key_preview_label);
    composer_footer.append(&create_project_btn);
    sidebar.append(&composer_footer);

    paned.set_start_child(Some(&sidebar));
    paned.set_resize_start_child(false);
    paned.set_shrink_start_child(false);

    let content = gtk::Box::new(gtk::Orientation::Horizontal, 0);
    content.set_hexpand(true);
    content.set_vexpand(true);

    // Center pane: empty state OR board shell
    let center = gtk::Box::new(gtk::Orientation::Vertical, 0);
    center.add_css_class("bb-board-canvas");
    center.set_hexpand(true);
    center.set_vexpand(true);

    let empty_state = gtk::Box::new(gtk::Orientation::Vertical, 10);
    empty_state.add_css_class("bb-empty-state");
    empty_state.set_halign(gtk::Align::Center);
    empty_state.set_valign(gtk::Align::Center);
    empty_state.set_vexpand(true);
    empty_state.set_hexpand(false);

    let empty_mark = build_blood_drop_mark(20, 26);
    let empty_title = gtk::Label::new(Some("No project selected"));
    empty_title.add_css_class("bb-empty-title");
    let empty_hint = gtk::Label::new(Some(
        "Create a project in the sidebar to view its lanes and work items.",
    ));
    empty_hint.add_css_class("bb-empty-hint");
    empty_state.append(&empty_mark);
    empty_state.append(&empty_title);
    empty_state.append(&empty_hint);
    center.append(&empty_state);

    let board_shell = gtk::Box::new(gtk::Orientation::Vertical, 0);
    board_shell.set_hexpand(true);
    board_shell.set_vexpand(true);
    board_shell.set_visible(false);

    // "+ ADD LANE" toolbar
    let add_lane_bar = gtk::Box::new(gtk::Orientation::Horizontal, 8);
    add_lane_bar.add_css_class("bb-toolbar");
    let add_lane_label = gtk::Label::new(Some("ADD LANE"));
    add_lane_label.add_css_class("bb-eyebrow");
    let new_lane_entry = gtk::Entry::builder()
        .placeholder_text("Lane name…")
        .hexpand(true)
        .build();
    let status_labels: Vec<&str> = TaskStatus::CREATABLE
        .iter()
        .map(|s| s.label())
        .collect();
    let new_lane_status = gtk::DropDown::from_strings(&status_labels);
    new_lane_status.set_selected(0);
    let add_lane_btn = gtk::Button::with_label("Add");
    add_lane_btn.add_css_class("bb-btn-secondary");
    add_lane_bar.append(&add_lane_label);
    add_lane_bar.append(&new_lane_entry);
    add_lane_bar.append(&new_lane_status);
    add_lane_bar.append(&add_lane_btn);
    board_shell.append(&add_lane_bar);

    let lanes_container = gtk::Box::new(gtk::Orientation::Horizontal, 12);
    lanes_container.set_margin_top(12);
    lanes_container.set_margin_bottom(12);
    lanes_container.set_margin_start(12);
    lanes_container.set_margin_end(12);
    lanes_container.set_vexpand(true);

    let board_scroll = gtk::ScrolledWindow::builder()
        .hscrollbar_policy(gtk::PolicyType::Automatic)
        .vscrollbar_policy(gtk::PolicyType::Never)
        .hexpand(true)
        .vexpand(true)
        .child(&lanes_container)
        .build();
    board_shell.append(&board_scroll);
    center.append(&board_shell);

    content.append(&center);

    // Right pane: Task detail editor (hidden until a task is selected)
    let detail_pane = gtk::Box::new(gtk::Orientation::Vertical, 8);
    detail_pane.add_css_class("bb-detail");
    detail_pane.set_width_request(320);
    detail_pane.set_hexpand(false);
    detail_pane.set_vexpand(true);
    detail_pane.set_visible(false);
    content.append(&detail_pane);

    paned.set_end_child(Some(&content));
    paned.set_resize_end_child(true);
    paned.set_shrink_end_child(false);

    root.append(&paned);
    window.set_child(Some(&root));

    let app = Rc::new(App {
        bridge,
        abi_version,
        state: RefCell::new(BoardState::default()),
        project_header_box,
        project_key_stamp,
        project_name_label,
        status_label,
        error_banner,
        error_label,
        projects_list,
        new_project_entry,
        key_preview_label,
        empty_state,
        board_shell,
        new_lane_entry,
        new_lane_status,
        lanes_container,
        detail_pane,
    });

    // Wire dismiss error button
    {
        let app_ref = Rc::clone(&app);
        dismiss_error_btn.connect_clicked(move |_| {
            app_ref.clear_error();
        });
    }

    // Wire live project key preview via suggest_project_key
    {
        let app_ref = Rc::clone(&app);
        app.new_project_entry.connect_changed(move |_| {
            app_ref.update_project_key_preview();
        });
    }

    // Wire Create project button + Enter key
    {
        let app_ref = Rc::clone(&app);
        create_project_btn.connect_clicked(move |_| {
            app_ref.handle_create_project();
        });
    }
    {
        let app_ref = Rc::clone(&app);
        app.new_project_entry.connect_activate(move |_| {
            app_ref.handle_create_project();
        });
    }

    // Wire Add lane button + Enter key
    {
        let app_ref = Rc::clone(&app);
        add_lane_btn.connect_clicked(move |_| {
            app_ref.handle_create_lane();
        });
    }
    {
        let app_ref = Rc::clone(&app);
        app.new_lane_entry.connect_activate(move |_| {
            app_ref.handle_create_lane();
        });
    }

    // Initial load from Blood core
    app.refresh_from_core();
    window
}

impl App {
    fn set_error(&self, message: impl Into<String>) {
        let message = message.into();
        self.state.borrow_mut().error = Some(message.clone());
        self.error_label.set_text(&message);
        self.error_banner.set_visible(true);
    }

    fn show_bridge_error(&self, error: &BridgeError) {
        self.set_error(format_bridge_error(error));
    }

    fn clear_error(&self) {
        self.state.borrow_mut().error = None;
        self.error_label.set_text("");
        self.error_banner.set_visible(false);
    }

    fn update_project_key_preview(&self) {
        let name = self.new_project_entry.text().to_string();
        if name.trim().is_empty() {
            self.key_preview_label.set_text("Key: auto");
            return;
        }
        match &self.bridge {
            Ok(bridge) => match bridge.suggest_project_key(&name) {
                Ok(key) => self.key_preview_label.set_text(&format!("Key: {key}")),
                Err(_) => self.key_preview_label.set_text("Key: —"),
            },
            Err(_) => self.key_preview_label.set_text("Key: unavailable"),
        }
    }

    fn refresh_from_core(self: &Rc<Self>) {
        match &self.bridge {
            Ok(bridge) => {
                let result = self.state.borrow_mut().refresh_from(bridge);
                if let Err(err) = result {
                    self.show_bridge_error(&err);
                }
            }
            Err(err) => {
                self.show_bridge_error(err);
            }
        }
        self.render_all();
    }

    fn render_all(self: &Rc<Self>) {
        self.render_header();
        self.render_sidebar_projects();
        self.render_board();
        self.render_detail_pane();
        self.update_project_key_preview();
    }

    fn render_header(&self) {
        let (active_project, data_version) = {
            let state = self.state.borrow();
            (state.active_project().cloned(), state.data_version)
        };

        let header_summary = format_project_header(active_project.as_ref());
        self.project_header_box
            .set_tooltip_text(Some(&header_summary));

        match active_project {
            Some(project) => {
                self.project_key_stamp.set_text(&project.key);
                self.project_key_stamp.set_visible(true);
                self.project_name_label.set_text(&project.name);
                self.project_name_label.remove_css_class("bb-dim");
            }
            None => {
                self.project_key_stamp.set_text("");
                self.project_key_stamp.set_visible(false);
                self.project_name_label.set_text("No project selected");
                self.project_name_label.add_css_class("bb-dim");
            }
        }

        self.status_label.set_tooltip_text(Some(&format!(
            "Core ABI {} · data v{}",
            self.abi_version, data_version
        )));
    }

    fn render_sidebar_projects(self: &Rc<Self>) {
        clear_box(&self.projects_list);
        let (projects, selected_id) = {
            let state = self.state.borrow();
            (state.projects.clone(), state.selected_project_id.clone())
        };

        if projects.is_empty() {
            let empty = gtk::Label::new(Some("No active projects yet."));
            empty.set_xalign(0.0);
            empty.add_css_class("bb-dim");
            empty.add_css_class("bb-small");
            self.projects_list.append(&empty);
            return;
        }

        for project in projects {
            let is_selected = selected_id.as_deref() == Some(project.id.as_str());
            let row_content = gtk::Box::new(gtk::Orientation::Horizontal, 8);
            row_content.set_valign(gtk::Align::Center);

            let key_label = gtk::Label::new(Some(&project.key));
            key_label.add_css_class("bb-project-key");

            let name_label = gtk::Label::new(Some(&project.name));
            name_label.set_xalign(0.0);
            name_label.set_hexpand(true);
            name_label.set_ellipsize(gtk::pango::EllipsizeMode::End);
            name_label.add_css_class("bb-project-name");

            row_content.append(&key_label);
            row_content.append(&name_label);

            let button = gtk::Button::new();
            button.set_child(Some(&row_content));
            button.add_css_class("bb-project-row");
            if is_selected {
                button.add_css_class("bb-selected");
            }

            let app_ref = Rc::clone(self);
            let project_id = project.id.clone();
            button.connect_clicked(move |_| {
                {
                    let mut state = app_ref.state.borrow_mut();
                    state.selected_project_id = Some(project_id.clone());
                    state.selected_task_id = None;
                }
                app_ref.clear_error();
                app_ref.refresh_from_core();
            });

            self.projects_list.append(&button);
        }
    }

    fn render_board(self: &Rc<Self>) {
        clear_box(&self.lanes_container);

        let (active_project, lanes_with_tasks, selected_task_id) = {
            let state = self.state.borrow();
            let grouped: Vec<_> = state
                .lanes
                .iter()
                .map(|lane| {
                    let lane_tasks: Vec<_> = state
                        .tasks_in_lane(&lane.id)
                        .into_iter()
                        .cloned()
                        .collect();
                    (lane.clone(), lane_tasks)
                })
                .collect();
            (
                state.active_project().cloned(),
                grouped,
                state.selected_task_id.clone(),
            )
        };

        let Some(project) = active_project else {
            self.empty_state.set_visible(true);
            self.board_shell.set_visible(false);
            return;
        };

        self.empty_state.set_visible(false);
        self.board_shell.set_visible(true);

        for (lane, lane_tasks) in lanes_with_tasks {
            let status_class = lane_status_css_class(lane.status);

            let column = gtk::Box::new(gtk::Orientation::Vertical, 8);
            column.add_css_class("bb-lane");
            column.add_css_class(status_class);
            column.set_width_request(276);
            column.set_vexpand(true);

            // Lane header: name, status indicator + label, task count
            let lane_header = gtk::Box::new(gtk::Orientation::Horizontal, 6);
            let title_box = gtk::Box::new(gtk::Orientation::Vertical, 3);
            title_box.set_hexpand(true);

            let name_lbl = gtk::Label::new(Some(&lane.name));
            name_lbl.set_xalign(0.0);
            name_lbl.add_css_class("bb-lane-title");

            let status_row = gtk::Box::new(gtk::Orientation::Horizontal, 6);
            status_row.set_valign(gtk::Align::Center);

            let status_dot = gtk::Box::new(gtk::Orientation::Horizontal, 0);
            status_dot.set_valign(gtk::Align::Center);
            status_dot.add_css_class("bb-status-dot");
            status_dot.add_css_class(status_class);

            let status_lbl = gtk::Label::new(Some(&lane.status.label().to_uppercase()));
            status_lbl.set_xalign(0.0);
            status_lbl.add_css_class("bb-lane-status");
            status_lbl.add_css_class(status_class);

            status_row.append(&status_dot);
            status_row.append(&status_lbl);

            title_box.append(&name_lbl);
            title_box.append(&status_row);

            let count_lbl = gtk::Label::new(Some(&lane_tasks.len().to_string()));
            count_lbl.add_css_class("bb-lane-count");
            count_lbl.set_valign(gtk::Align::Start);

            lane_header.append(&title_box);
            lane_header.append(&count_lbl);
            column.append(&lane_header);

            // Cards list
            let cards_box = gtk::Box::new(gtk::Orientation::Vertical, 6);
            for task in lane_tasks {
                let is_selected = selected_task_id.as_deref() == Some(task.id.as_str());
                let card_body = gtk::Box::new(gtk::Orientation::Vertical, 5);

                let id_lbl = gtk::Label::new(Some(&display_task_id(&project.key, task.number)));
                id_lbl.set_xalign(0.0);
                id_lbl.add_css_class("bb-card-id");
                card_body.append(&id_lbl);

                let title_lbl = gtk::Label::new(Some(&task.title));
                title_lbl.set_xalign(0.0);
                title_lbl.set_wrap(true);
                title_lbl.set_wrap_mode(gtk::pango::WrapMode::WordChar);
                title_lbl.add_css_class("bb-card-title");
                card_body.append(&title_lbl);

                let chips = task_badge_chips(&task);
                if !chips.is_empty() {
                    let badges_row = gtk::Box::new(gtk::Orientation::Horizontal, 4);
                    for chip in chips {
                        let lbl = gtk::Label::new(Some(&chip.label));
                        lbl.add_css_class("bb-badge");
                        lbl.add_css_class(chip.css_class);
                        badges_row.append(&lbl);
                    }
                    card_body.append(&badges_row);
                }

                let card_btn = gtk::Button::new();
                card_btn.set_child(Some(&card_body));
                card_btn.add_css_class("bb-card");
                if is_task_done(&task) || lane.status == TaskStatus::Done {
                    card_btn.add_css_class("bb-card-done");
                }
                if is_selected {
                    card_btn.add_css_class("bb-selected");
                }

                let app_ref = Rc::clone(self);
                let task_id = task.id.clone();
                card_btn.connect_clicked(move |_| {
                    app_ref.state.borrow_mut().selected_task_id = Some(task_id.clone());
                    app_ref.clear_error();
                    app_ref.render_board();
                    app_ref.render_detail_pane();
                });

                cards_box.append(&card_btn);
            }

            let cards_scroll = gtk::ScrolledWindow::builder()
                .hscrollbar_policy(gtk::PolicyType::Never)
                .vscrollbar_policy(gtk::PolicyType::Automatic)
                .vexpand(true)
                .child(&cards_box)
                .build();
            column.append(&cards_scroll);

            // Inline "+ Add task" composer
            let add_task_row = gtk::Box::new(gtk::Orientation::Horizontal, 4);
            let task_entry = gtk::Entry::builder()
                .placeholder_text("+ Add task…")
                .hexpand(true)
                .build();
            let task_add_btn = gtk::Button::with_label("+");
            task_add_btn.add_css_class("bb-btn-secondary");
            task_add_btn.add_css_class("bb-btn-icon");

            {
                let app_ref = Rc::clone(self);
                let lane_id = lane.id.clone();
                let entry_ref = task_entry.clone();
                task_add_btn.connect_clicked(move |_| {
                    app_ref.handle_create_task(&lane_id, &entry_ref);
                });
            }
            {
                let app_ref = Rc::clone(self);
                let lane_id = lane.id.clone();
                let entry_ref = task_entry.clone();
                task_entry.connect_activate(move |_| {
                    app_ref.handle_create_task(&lane_id, &entry_ref);
                });
            }

            add_task_row.append(&task_entry);
            add_task_row.append(&task_add_btn);
            column.append(&add_task_row);

            self.lanes_container.append(&column);
        }
    }

    fn render_detail_pane(self: &Rc<Self>) {
        clear_box(&self.detail_pane);

        let (project, lanes, task) = {
            let state = self.state.borrow();
            (
                state.active_project().cloned(),
                state.lanes.clone(),
                state.selected_task().cloned(),
            )
        };

        let (Some(project), Some(task)) = (project, task) else {
            self.detail_pane.set_visible(false);
            return;
        };

        self.detail_pane.set_visible(true);

        // Header: crimson-accented Display ID stamp + spacer + Close button
        let header = gtk::Box::new(gtk::Orientation::Horizontal, 8);
        header.set_valign(gtk::Align::Center);

        let id_lbl = gtk::Label::new(Some(&display_task_id(&project.key, task.number)));
        id_lbl.add_css_class("bb-detail-id");

        let spacer = gtk::Box::new(gtk::Orientation::Horizontal, 0);
        spacer.set_hexpand(true);

        let close_btn = gtk::Button::with_label("Close");
        close_btn.add_css_class("bb-btn-ghost");
        {
            let app_ref = Rc::clone(self);
            close_btn.connect_clicked(move |_| {
                app_ref.state.borrow_mut().selected_task_id = None;
                app_ref.render_board();
                app_ref.render_detail_pane();
            });
        }
        header.append(&id_lbl);
        header.append(&spacer);
        header.append(&close_btn);
        self.detail_pane.append(&header);

        let header_sep = gtk::Separator::new(gtk::Orientation::Horizontal);
        header_sep.add_css_class("bb-hsep");
        self.detail_pane.append(&header_sep);

        // Title
        self.detail_pane.append(&field_label("TITLE"));
        let title_entry = gtk::Entry::builder().text(&task.title).build();
        self.detail_pane.append(&title_entry);

        // Notes
        self.detail_pane.append(&field_label("NOTES"));
        let notes_view = gtk::TextView::new();
        notes_view.add_css_class("bb-notes-view");
        notes_view.set_wrap_mode(gtk::WrapMode::WordChar);
        notes_view.buffer().set_text(&task.notes);
        let notes_scroll = gtk::ScrolledWindow::builder()
            .hscrollbar_policy(gtk::PolicyType::Never)
            .vscrollbar_policy(gtk::PolicyType::Automatic)
            .min_content_height(130)
            .vexpand(true)
            .child(&notes_view)
            .build();
        notes_scroll.add_css_class("bb-notes-frame");
        self.detail_pane.append(&notes_scroll);

        // Lane dropdown
        self.detail_pane.append(&field_label("LANE"));
        let lane_names: Vec<&str> = lanes.iter().map(|l| l.name.as_str()).collect();
        let lane_dropdown = gtk::DropDown::from_strings(&lane_names);
        let current_lane_idx = lanes
            .iter()
            .position(|l| l.id == task.lane_id)
            .unwrap_or(0);
        lane_dropdown.set_selected(current_lane_idx as u32);
        self.detail_pane.append(&lane_dropdown);

        // Priority dropdown
        self.detail_pane.append(&field_label("PRIORITY"));
        let priority_labels: Vec<&str> = Priority::ALL.iter().map(|p| p.label()).collect();
        let priority_dropdown = gtk::DropDown::from_strings(&priority_labels);
        let current_priority_idx = Priority::ALL
            .iter()
            .position(|p| *p == task.priority)
            .unwrap_or(0);
        priority_dropdown.set_selected(current_priority_idx as u32);
        self.detail_pane.append(&priority_dropdown);

        // Kind dropdown
        self.detail_pane.append(&field_label("KIND"));
        let kind_labels: Vec<&str> = TaskKind::ALL.iter().map(|k| k.label()).collect();
        let kind_dropdown = gtk::DropDown::from_strings(&kind_labels);
        let current_kind_idx = TaskKind::ALL
            .iter()
            .position(|k| *k == task.kind)
            .unwrap_or(0);
        kind_dropdown.set_selected(current_kind_idx as u32);
        self.detail_pane.append(&kind_dropdown);

        // Optional Due Date
        self.detail_pane
            .append(&field_label("DUE DATE (YYYY-MM-DD)"));
        let due_entry = gtk::Entry::builder()
            .placeholder_text("YYYY-MM-DD")
            .text(task.due_date.as_deref().unwrap_or(""))
            .build();
        self.detail_pane.append(&due_entry);

        // Save + Archive buttons
        let actions = gtk::Box::new(gtk::Orientation::Horizontal, 8);
        actions.set_margin_top(6);

        let save_btn = gtk::Button::with_label("Save");
        save_btn.add_css_class("bb-btn-primary");
        save_btn.set_hexpand(true);

        let archive_btn = gtk::Button::with_label("Archive");
        archive_btn.add_css_class("bb-btn-danger");

        {
            let app_ref = Rc::clone(self);
            let base_task = task.clone();
            let lanes_snapshot = lanes.clone();
            let title_ref = title_entry.clone();
            let notes_ref = notes_view.clone();
            let lane_dd = lane_dropdown.clone();
            let priority_dd = priority_dropdown.clone();
            let kind_dd = kind_dropdown.clone();
            let due_ref = due_entry.clone();

            save_btn.connect_clicked(move |_| {
                let Ok(bridge) = &app_ref.bridge else {
                    if let Err(err) = &app_ref.bridge {
                        app_ref.show_bridge_error(err);
                    }
                    return;
                };

                let title = title_ref.text().to_string();
                let buf = notes_ref.buffer();
                let notes = buf.text(&buf.start_iter(), &buf.end_iter(), false).to_string();
                let priority = Priority::ALL
                    .get(priority_dd.selected() as usize)
                    .copied()
                    .unwrap_or(Priority::NoPriority);
                let kind = TaskKind::ALL
                    .get(kind_dd.selected() as usize)
                    .copied()
                    .unwrap_or(TaskKind::Task);
                let due_input = due_ref.text().to_string();

                let target_lane_id = lanes_snapshot
                    .get(lane_dd.selected() as usize)
                    .map(|l| l.id.clone())
                    .unwrap_or_else(|| base_task.lane_id.clone());
                let target_index = app_ref.state.borrow().task_count_in_lane(&target_lane_id) as u32;

                let edited =
                    apply_task_edits(&base_task, &title, &notes, priority, kind, &due_input);

                match save_task_changes(bridge, &base_task, &edited, &target_lane_id, target_index) {
                    Ok(_) => {
                        app_ref.clear_error();
                        app_ref.refresh_from_core();
                    }
                    Err(err) => {
                        // Keep the editor widgets intact so the user can fix invalid input.
                        app_ref.show_bridge_error(&err);
                    }
                }
            });
        }

        {
            let app_ref = Rc::clone(self);
            let task_id = task.id.clone();
            archive_btn.connect_clicked(move |_| {
                let Ok(bridge) = &app_ref.bridge else {
                    if let Err(err) = &app_ref.bridge {
                        app_ref.show_bridge_error(err);
                    }
                    return;
                };
                match bridge.archive_task(&task_id) {
                    Ok(_) => {
                        app_ref.state.borrow_mut().selected_task_id = None;
                        app_ref.clear_error();
                        app_ref.refresh_from_core();
                    }
                    Err(err) => app_ref.show_bridge_error(&err),
                }
            });
        }

        actions.append(&save_btn);
        actions.append(&archive_btn);
        self.detail_pane.append(&actions);
    }

    fn handle_create_project(self: &Rc<Self>) {
        let Ok(bridge) = &self.bridge else {
            if let Err(err) = &self.bridge {
                self.show_bridge_error(err);
            }
            return;
        };
        let name = self.new_project_entry.text().to_string();
        match bridge.create_project(&name, None) {
            Ok(project) => {
                self.new_project_entry.set_text("");
                {
                    let mut state = self.state.borrow_mut();
                    state.selected_project_id = Some(project.id);
                    state.selected_task_id = None;
                }
                self.clear_error();
                self.refresh_from_core();
            }
            Err(err) => self.show_bridge_error(&err),
        }
    }

    fn handle_create_lane(self: &Rc<Self>) {
        let Ok(bridge) = &self.bridge else {
            if let Err(err) = &self.bridge {
                self.show_bridge_error(err);
            }
            return;
        };
        let Some(project_id) = self.state.borrow().selected_project_id.clone() else {
            self.set_error("Select or create a project before adding a lane.");
            return;
        };
        let name = self.new_lane_entry.text().to_string();
        let status = TaskStatus::CREATABLE
            .get(self.new_lane_status.selected() as usize)
            .copied()
            .unwrap_or(TaskStatus::Todo);
        match bridge.create_lane(&project_id, &name, status) {
            Ok(_) => {
                self.new_lane_entry.set_text("");
                self.clear_error();
                self.refresh_from_core();
            }
            Err(err) => self.show_bridge_error(&err),
        }
    }

    fn handle_create_task(self: &Rc<Self>, lane_id: &str, entry: &gtk::Entry) {
        let Ok(bridge) = &self.bridge else {
            if let Err(err) = &self.bridge {
                self.show_bridge_error(err);
            }
            return;
        };
        let title = entry.text().to_string();
        match bridge.create_task(lane_id, &title, false) {
            Ok(_) => {
                entry.set_text("");
                self.clear_error();
                self.refresh_from_core();
            }
            Err(err) => self.show_bridge_error(&err),
        }
    }
}

/// Renders the Blood crimson drop silhouette via Cairo bezier curves + circular bulb.
fn build_blood_drop_mark(width: i32, height: i32) -> gtk::DrawingArea {
    let area = gtk::DrawingArea::new();
    area.set_content_width(width);
    area.set_content_height(height);
    area.set_valign(gtk::Align::Center);
    area.set_halign(gtk::Align::Center);
    area.set_draw_func(|_, cr, w, h| {
        let w = w as f64;
        let h = h as f64;
        if w <= 2.0 || h <= 2.0 {
            return;
        }
        let cx = w * 0.5;
        let pad = 0.6;
        let top = pad;
        let bottom = h - pad;
        let r = ((w - pad * 2.0) * 0.5).min((bottom - top) * 0.36);
        let cy = bottom - r;

        cr.move_to(cx, top);
        cr.curve_to(
            cx + r * 0.24,
            top + (cy - top) * 0.34,
            cx + r,
            cy - r * 0.58,
            cx + r,
            cy,
        );
        cr.arc(cx, cy, r, 0.0, PI);
        cr.curve_to(
            cx - r,
            cy - r * 0.58,
            cx - r * 0.24,
            top + (cy - top) * 0.34,
            cx,
            top,
        );
        cr.close_path();

        // Blood crimson (#e01e32)
        cr.set_source_rgb(224.0 / 255.0, 30.0 / 255.0, 50.0 / 255.0);
        let _ = cr.fill();
    });
    area
}

fn field_label(text: &str) -> gtk::Label {
    let label = gtk::Label::new(Some(text));
    label.set_xalign(0.0);
    label.add_css_class("bb-field-label");
    label
}

fn clear_box(container: &gtk::Box) {
    while let Some(child) = container.first_child() {
        container.remove(&child);
    }
}

fn install_css() {
    let provider = gtk::CssProvider::new();
    provider.load_from_string(APP_CSS);
    if let Some(display) = gtk::gdk::Display::default() {
        gtk::style_context_add_provider_for_display(
            &display,
            &provider,
            gtk::STYLE_PROVIDER_PRIORITY_APPLICATION,
        );
    }
}
