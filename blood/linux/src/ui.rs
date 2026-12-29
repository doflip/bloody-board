//! The window: its frame, the page header, errors, and what happens when something is opened.

use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::time::Duration;

use gtk::prelude::*;
use gtk::{gdk, glib};
use gtk4 as gtk;

use crate::board::Board;
use crate::bridge::{Bridge, BridgeError, EXPECTED_ABI_VERSION, Project, TaskStatus};
use crate::icons::{self, Icon};
use crate::live::Watch;
use crate::panel::Panel;
use crate::repository::{self, RepositoryForm};
use crate::search::{Search, is_search_key};
use crate::sidebar::Sidebar;
use crate::state::{BoardState, format_bridge_error, format_project_header, format_version_stamp};
use crate::waiting::{Changes, SignAt};
use crate::widgets::{self, hbox, label, spacer, vbox};
use crate::worker::Core;

const APP_CSS: &str = include_str!("style.css");

/// Below this width an open task takes the place of the sidebar.
const NARROW: i32 = 1100;

/// The window appears after this time even if the board has not been read yet.
const FIRST_LOOK: Duration = Duration::from_millis(100);

pub struct App {
    pub core: Rc<Core>,
    /// Whether the data file could be opened. Not known at first.
    pub usable: Cell<Option<bool>>,
    pub changes: Changes,
    /// Says what the window waits for when there is no better place for it.
    pub header_sign: gtk::Label,
    /// What is said there about a project that is being opened.
    pub opening: RefCell<String>,
    pub state: RefCell<BoardState>,
    pub window: gtk::ApplicationWindow,
    pub sidebar: Sidebar,
    pub board: Board,
    pub panel: Panel,
    pub search: Search,
    /// Everything but the search window, which lies over it.
    pub under_search: gtk::Box,
    pub watch: Watch,
    page: gtk::Box,
    pub header: Header,
    error: ErrorBanner,
    kept: TextBanner,
    unsent: TextBanner,
    /// Set while the question about unsaved text is open.
    pub closing: Cell<bool>,
    empty: gtk::Box,
    narrow: Cell<bool>,
}

pub struct Header {
    root: gtk::Box,
    mark: gtk::Box,
    /// The project that `mark` shows.
    marked: RefCell<Option<Project>>,
    name: gtk::Label,
    /// What is shown of the project.
    page: gtk::Box,
    pub menu: gtk::MenuButton,
    pub menu_pages: gtk::Stack,
    pub repository: RepositoryForm,
    add_lane: gtk::Button,
    data_version: gtk::Label,
    lane_name: gtk::Entry,
    lane_status: gtk::DropDown,
    create_lane: gtk::Button,
    lane_sign: gtk::Label,
}

struct ErrorBanner {
    root: gtk::Box,
    text: gtk::Label,
    dismiss: gtk::Button,
}

impl Header {
    fn new(sign: &gtk::Label) -> Self {
        // The menu of the project, and in its place a form once that is chosen.
        let menu_page = vbox(0);
        let add_lane = widgets::menu_item(Some(Icon::Plus), "Add a lane");
        menu_page.append(&add_lane);
        let repository = RepositoryForm::new();
        menu_page.append(&repository.item);
        let about = vbox(2);
        about.add_css_class("bb-about");
        about.append(&label("Bloody Board", "bb-section"));
        // A core with another version is not opened.
        let abi = EXPECTED_ABI_VERSION;
        let stamp = format_version_stamp(env!("BLOODY_BOARD_VERSION"), abi, env!("BLOOD_BUILD"));
        let data_version = widgets::paragraph("", "bb-version");
        for line in stamp.split(" · ") {
            let line = widgets::paragraph(line, "bb-version");
            line.set_selectable(true);
            line.set_focusable(false);
            about.append(&line);
        }
        about.append(&data_version);
        menu_page.append(&about);

        let lane_form = widgets::form("Add a lane");
        let lane_name = widgets::entry("Lane name", "Lane name");
        let statuses = TaskStatus::CREATABLE.map(TaskStatus::label);
        let lane_status = widgets::select(&statuses, 0, "Status of the lane");
        lane_status.set_hexpand(true);
        let create_lane = widgets::text_button("Create", "bb-primary");
        lane_form.append(&lane_name);
        let foot = hbox(8);
        foot.append(&lane_status);
        foot.append(&create_lane);
        lane_form.append(&foot);
        let lane_sign = widgets::sign();
        lane_form.append(&lane_sign);

        let menu_pages = gtk::Stack::new();
        menu_pages.set_vhomogeneous(false);
        menu_pages.add_named(&menu_page, Some("menu"));
        menu_pages.add_named(&lane_form, Some("lane"));
        menu_pages.add_named(&repository.root, Some(repository::PAGE));
        let menu = widgets::popover_button(&icons::icon(Icon::Dots), "bb-icon-button", &menu_pages);
        icons::name_control(&menu, "Project menu");

        let root = hbox(12);
        root.add_css_class("bb-header");
        let mark = hbox(0);
        mark.set_valign(gtk::Align::Center);
        let name = label("", "bb-project-name");
        root.append(&mark);
        root.append(&name);
        let page = hbox(12);
        page.append(&icons::icon(Icon::Next));
        page.append(&icons::icon(Icon::Layers));
        page.append(&label("Work items", "bb-page-name"));
        root.append(&page);
        root.append(&spacer());
        root.append(sign);
        root.append(&menu);
        Self {
            root,
            mark,
            marked: RefCell::default(),
            name,
            page,
            menu,
            menu_pages,
            repository,
            add_lane,
            data_version,
            lane_name,
            lane_status,
            create_lane,
            lane_sign,
        }
    }
}

impl ErrorBanner {
    fn new() -> Self {
        let root = gtk::Box::builder()
            .spacing(10)
            .accessible_role(gtk::AccessibleRole::Alert)
            .visible(false)
            .build();
        root.add_css_class("bb-error");
        root.append(&icons::icon(Icon::Alert));
        let word = label("Error", "bb-error-word");
        word.set_ellipsize(gtk::pango::EllipsizeMode::None);
        root.append(&word);
        let text = widgets::paragraph("", "bb-error-text");
        text.set_hexpand(true);
        root.append(&text);
        let dismiss = widgets::icon_button(Icon::Close, "Dismiss the error");
        root.append(&dismiss);
        Self {
            root,
            text,
            dismiss,
        }
    }
}

/// Says that something typed is in no place where the person would see it, and what to do about it.
struct TextBanner {
    root: gtk::Box,
    text: gtk::Label,
    act: gtk::Button,
    discard: gtk::Button,
}

impl TextBanner {
    fn new(act: &str) -> Self {
        let root = hbox(10);
        root.set_visible(false);
        root.add_css_class("bb-kept");
        let icon = icons::icon(Icon::Alert);
        icon.add_css_class("bb-notice-word");
        root.append(&icon);
        let text = widgets::paragraph("", "bb-kept-text");
        text.set_hexpand(true);
        root.append(&text);
        text.set_selectable(true);
        text.set_focusable(false);
        let act = widgets::text_button(act, "bb-secondary");
        root.append(&act);
        let discard = widgets::text_button("Discard", "bb-secondary");
        root.append(&discard);
        Self {
            root,
            text,
            act,
            discard,
        }
    }
}

/// Builds the window and shows it as soon as there is something in it, or after a moment.
pub fn open_window(application: &gtk::Application, core: Rc<Core>) {
    install_css();

    let window = gtk::ApplicationWindow::builder()
        .application(application)
        .title("Bloody Board")
        .default_width(1280)
        .default_height(800)
        .build();
    window.add_css_class("bb-window");

    let header_sign = widgets::sign();
    header_sign.set_wrap(false);
    let app = Rc::new(App {
        watch: Watch::default(),
        core,
        usable: Cell::new(None),
        changes: Changes::default(),
        opening: RefCell::default(),
        state: RefCell::new(BoardState::default()),
        window: window.clone(),
        sidebar: Sidebar::new(),
        board: Board::new(),
        panel: Panel::new(),
        search: Search::new(),
        under_search: hbox(0),
        page: vbox(0),
        header: Header::new(&header_sign),
        header_sign,
        error: ErrorBanner::new(),
        kept: TextBanner::new("Show my text"),
        unsent: TextBanner::new("Try again"),
        closing: Cell::new(false),
        empty: vbox(10),
        narrow: Cell::new(false),
    });

    app.page.set_hexpand(true);
    app.page.append(&app.header.root);
    app.page.append(&app.board.toolbar);
    app.page.append(&app.error.root);
    app.page.append(&app.kept.root);
    app.page.append(&app.unsent.root);
    app.page.append(&app.board.scroll);
    app.page.append(&app.empty);

    let root = &app.under_search;
    root.append(&app.sidebar.root);
    root.append(&app.page);
    root.append(&app.panel.root);
    let layers = gtk::Overlay::new();
    layers.set_child(Some(root));
    layers.add_overlay(&app.search.root);
    window.set_child(Some(&layers));

    app.connect_header();
    app.connect_sidebar();
    app.connect_board();
    app.connect_search();
    app.connect_keys();
    app.watch_width();
    app.watch_store();
    app.ask_before_closing();

    app.render_header();
    let early = Rc::clone(&app);
    glib::timeout_add_local_once(FIRST_LOOK, move || early.appear());
    glib::spawn_future_local(app.open_board());
}

impl App {
    async fn open_board(self: Rc<Self>) {
        self.read_board().await;
        self.appear();
    }

    /// Only once, because the person may be in another window by the second time.
    fn appear(&self) {
        if !self.window.is_visible() {
            self.window.present();
        }
    }

    fn connect_header(self: &Rc<Self>) {
        let header = &self.header;
        let app = Rc::clone(self);
        self.error.dismiss.connect_clicked(move |_| {
            app.watch.dismiss_failure();
            app.clear_error();
        });
        let app = Rc::clone(self);
        self.kept
            .act
            .connect_clicked(move |_| app.show_gone_edits());
        self.kept.discard.set_visible(false);
        let app = Rc::clone(self);
        self.unsent.act.connect_clicked(move |_| {
            app.retry_unsent();
        });
        let app = Rc::clone(self);
        self.unsent
            .discard
            .connect_clicked(move |_| app.discard_unsent());
        self.connect_repository();
        let app = Rc::clone(self);
        header.add_lane.connect_clicked(move |_| {
            app.header.menu_pages.set_visible_child_name("lane");
            app.header.lane_name.grab_focus();
        });
        let app = Rc::clone(self);
        header
            .lane_name
            .connect_activate(move |_| app.handle_create_lane());
        let app = Rc::clone(self);
        header
            .create_lane
            .connect_clicked(move |_| app.handle_create_lane());
        if let Some(popover) = header.menu.popover() {
            self.show_signs_after(&popover);
            let pages = header.menu_pages.clone();
            let app = Rc::clone(self);
            popover.connect_show(move |_| {
                pages.set_visible_child_name("menu");
                let version = app.state.borrow().data_version;
                app.header
                    .data_version
                    .set_text(&format!("data v{version}"));
            });
        }
    }

    /// Ctrl K for the search, Ctrl N for a new work item and Alt 1 to 9 for the projects.
    fn connect_keys(self: &Rc<Self>) {
        let keys = gtk::EventControllerKey::new();
        let app = Rc::clone(self);
        keys.connect_key_pressed(move |_, key, _, held| {
            if is_search_key(key, held) {
                app.open_search();
                return glib::Propagation::Stop;
            }
            let held = held & gtk::accelerator_get_default_mod_mask();
            if held == gdk::ModifierType::CONTROL_MASK && key == gdk::Key::n {
                app.close_search();
                app.open_task_form();
                return glib::Propagation::Stop;
            }
            let digit = key.to_unicode().and_then(|key| key.to_digit(10));
            match digit {
                Some(digit @ 1..=9) if held == gdk::ModifierType::ALT_MASK => {
                    app.close_search();
                    app.open_project_at(digit as usize - 1);
                    glib::Propagation::Stop
                }
                _ => glib::Propagation::Proceed,
            }
        });
        self.window.add_controller(keys);
    }

    fn watch_width(self: &Rc<Self>) {
        let app = Rc::clone(self);
        self.window.connect_realize(move |window| {
            let Some(surface) = window.surface() else {
                return;
            };
            let app = Rc::clone(&app);
            surface.connect_width_notify(move |surface| {
                app.narrow.set(surface.width() < NARROW);
                // Not from here, in the middle of the layout.
                let app = Rc::clone(&app);
                glib::idle_add_local_once(move || app.update_sidebar_visibility());
            });
        });
    }

    pub fn update_sidebar_visibility(&self) {
        let shown = !(self.narrow.get() && self.panel.is_open());
        self.sidebar.root.set_visible(shown);
        let mut classes = vec!["bb-page"];
        if !shown {
            classes.push("bb-no-sidebar");
        }
        if self.panel.is_open() {
            classes.push("bb-beside-panel");
        }
        if self.page.css_classes() != classes {
            // Otherwise GTK would restyle every card on the board.
            self.page.set_css_classes(&classes);
        }
    }

    // Errors

    pub fn set_error(&self, message: impl Into<String>) {
        let message = message.into();
        if self.state.borrow().error.as_ref() == Some(&message) {
            // A screen reader need not say it again.
            return;
        }
        self.error.text.set_text(&message);
        self.error.root.set_visible(true);
        self.state.borrow_mut().error = Some(message);
    }

    pub fn show_bridge_error(&self, error: &BridgeError) {
        self.set_error(format_bridge_error(error));
    }

    /// Takes `message` back if it is the one that is shown.
    pub fn withdraw_error(&self, message: &str) {
        if self.state.borrow().error.as_deref() == Some(message) {
            self.clear_error();
        }
    }

    /// Clears what the last action said. That the data file can't be used stays until it can.
    pub fn clear_error(&self) {
        if let Some(standing) = self.watch.standing_failure() {
            return self.set_error(standing);
        }
        self.state.borrow_mut().error = None;
        self.error.text.set_text("");
        self.error.root.set_visible(false);
    }

    // Showing

    pub fn render_header(&self) {
        let state = self.state.borrow();
        let header = &self.header;
        let project = state.active_project();
        header.page.set_visible(project.is_some());
        header.add_lane.set_sensitive(project.is_some());
        header.repository.item.set_sensitive(project.is_some());
        self.board.toolbar.set_visible(project.is_some());
        self.board.scroll.set_visible(project.is_some());
        self.empty
            .set_visible(project.is_none() && self.usable.get().is_some());
        let summary = format_project_header(project);
        header.name.set_tooltip_text(Some(&summary));
        if header.marked.borrow().as_ref() != project {
            widgets::clear(&header.mark);
            if let Some(project) = project {
                header.mark.append(&widgets::project_mark(project, 20));
            }
            header.marked.replace(project.cloned());
        }
        header.name.set_text(match project {
            Some(project) => &project.name,
            None if self.usable.get().is_none() => "",
            None => "No project",
        });
    }

    /// The page when there is no project: a way to the first one, or none if the file can't be
    /// used at all.
    pub fn fill_empty_page(self: &Rc<Self>, usable: bool) {
        let empty = &self.empty;
        empty.add_css_class("bb-empty");
        empty.set_valign(gtk::Align::Center);
        empty.set_vexpand(true);
        empty.append(&icons::mark(40));
        let (title, hint) = if usable {
            (
                "No projects yet",
                "A project has lanes, and the lanes hold your work items.",
            )
        } else {
            ("No board to show", "The data file could not be opened.")
        };
        for (text, class) in [(title, "bb-empty-title"), (hint, "bb-empty-hint")] {
            let line = widgets::paragraph(text, class);
            line.set_xalign(0.5);
            line.set_justify(gtk::Justification::Center);
            empty.append(&line);
        }
        if usable {
            let create = widgets::text_button("New project", "bb-primary");
            create.set_halign(gtk::Align::Center);
            let app = Rc::clone(self);
            create.connect_clicked(move |_| app.open_project_form());
            empty.append(&create);
        }
    }

    // Opening things

    /// The project that is shown stays until the other one has been read.
    pub fn open_project(self: &Rc<Self>, id: &str) {
        self.watch.want_project(id);
        self.clear_error();
        self.refresh();
    }

    pub fn open_task(self: &Rc<Self>, id: &str) {
        self.clear_error();
        if self
            .panel
            .parts()
            .is_some_and(|parts| parts.task_id() == id)
        {
            return;
        }
        self.leave_task();
        self.state.borrow_mut().selected_task_id = Some(id.to_string());
        self.render_panel();
        self.render_board();
    }

    pub fn close_task(self: &Rc<Self>) {
        let closed = self.panel.parts().map(|parts| parts.task_id());
        self.leave_task();
        self.render_panel();
        self.render_board();
        if let Some(id) = closed {
            self.focus_card(&id);
        }
    }

    /// The unsaved edits of closed tasks that have no card to open them with.
    pub fn show_kept_notice(&self) {
        let edits = self.unsaved_edits();
        let open = self.panel.parts().map(|parts| parts.task_id());
        let gone: Vec<String> = edits
            .iter()
            .filter(|kept| kept.is_gone() && open.as_deref() != Some(kept.task_id()))
            .map(|kept| kept.content.task_name())
            .collect();
        self.kept.root.set_visible(!gone.is_empty());
        let text = match gone.as_slice() {
            [] => return,
            [one] => format!("{one} is no longer on the board, but your unsaved text is kept."),
            more => format!(
                "{} tasks with unsaved text are no longer on the board. The text is kept.",
                more.len()
            ),
        };
        self.kept.text.set_text(&text);
    }

    fn show_gone_edits(self: &Rc<Self>) {
        let edits = self.unsaved_edits();
        let open = self.panel.parts().map(|parts| parts.task_id());
        let next = edits
            .into_iter()
            .find(|kept| kept.is_gone() && open.as_deref() != Some(kept.task_id()));
        if let Some(kept) = next {
            let app = Rc::clone(self);
            glib::spawn_future_local(async move { app.open_gone_task(&kept).await });
        }
    }

    /// The titles of work items that could not be created and are not in their form any more.
    pub fn show_unsent_notice(&self) {
        let unsent = self.board.unsent.borrow();
        self.unsent.root.set_visible(!unsent.is_empty());
        let Some(first) = unsent.first() else {
            return;
        };
        let mut text = format!(
            "“{}” was not created in “{}”.",
            first.title, first.lane_name
        );
        if unsent.len() > 1 {
            text.push_str(&format!(" {} more were not created.", unsent.len() - 1));
        }
        self.unsent.text.set_text(&text);
    }

    fn handle_create_lane(self: &Rc<Self>) {
        let Some(project_id) = self.state.borrow().selected_project_id.clone() else {
            return;
        };
        let header = &self.header;
        let status = TaskStatus::CREATABLE
            .get(header.lane_status.selected() as usize)
            .copied()
            .unwrap_or(TaskStatus::Todo);
        let app = Rc::clone(self);
        glib::spawn_future_local(async move {
            let header = &app.header;
            let form = (&header.lane_name, &header.menu, &header.lane_sign);
            let create = move |b: &Bridge, name: &str| b.create_lane(&project_id, name, status);
            if app.create_named("New lane", form, create).await.is_some() {
                app.refresh();
            }
        });
    }

    /// Has `job` create something with the name in a form, unless that is under way. The name stays
    /// in the form until it is stored. Returns also whether the form was still open then.
    pub async fn create_named<T: Send + 'static>(
        self: &Rc<Self>,
        what: &str,
        (entry, button, sign): (&gtk::Entry, &gtk::MenuButton, &gtk::Label),
        job: impl FnOnce(&Bridge, &str) -> Result<T, BridgeError> + Send + 'static,
    ) -> Option<(T, bool)> {
        if self.is_changing_at(sign) {
            return None;
        }
        let name = entry.text().to_string();
        let item = (what.to_string(), name.clone());
        let underway = self.underway(Some(item), SignAt::Label(sign.clone()));
        let sent = name.clone();
        let made = underway.write("Creating", move |b| job(b, &sent)).await;
        let open = button.popover().is_some_and(|popover| popover.is_mapped());
        match made {
            Ok(made) => {
                if entry.text() == name {
                    entry.set_text("");
                    button.popdown();
                }
                Some((made, open))
            }
            Err(err) if open => {
                self.show_bridge_error(&err);
                None
            }
            Err(err) => {
                let why = format_bridge_error(&err);
                self.set_error(format!("“{name}” was not created. {why}"));
                None
            }
        }
    }
}

fn install_css() {
    let provider = gtk::CssProvider::new();
    provider.connect_parsing_error(|_, section, error| {
        eprintln!(
            "style.css {}: {error}",
            section.start_location().lines() + 1
        );
    });
    provider.load_from_string(APP_CSS);
    if let Some(display) = gdk::Display::default() {
        // Above the user's own gtk.css: this app has one look on every desktop.
        gtk::style_context_add_provider_for_display(
            &display,
            &provider,
            gtk::STYLE_PROVIDER_PRIORITY_USER + 1,
        );
    }
}
