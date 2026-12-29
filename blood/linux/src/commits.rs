//! The commit of a task: the Commit row in Details with its menu, and the form that links another.
//! What is chosen here happens at once, without the edits.

use std::cell::Cell;
use std::rc::Rc;

use gtk::glib;
use gtk::prelude::*;
use gtk4 as gtk;

use crate::bridge::{Bridge, BridgeError, Task};
use crate::history_tab::date_and_time;
use crate::icons::{self, Icon};
use crate::links::shown;
use crate::panel::{Content, Parts, What, property};
use crate::state::{format_bridge_error, short_commit};
use crate::ui::App;
use crate::waiting::SignAt;
use crate::widgets::{self, hbox, label, vbox};

/// `Oct 29, 2026 at 23:00`, in the time of this computer.
pub fn commit_time(date: &str) -> String {
    glib::DateTime::from_iso8601(date, None)
        .map(|at| date_and_time(at.to_unix() * 1000))
        .unwrap_or_else(|_| date.to_string())
}

/// Links the task to another commit, or to none if `id` is empty. `shown` is the task as the person saw
/// it: a commit that someone else has linked since is not replaced.
fn link(bridge: &Bridge, shown: &Task, id: &str) -> Result<Task, BridgeError> {
    let edited = Task {
        commit_id: (!id.is_empty()).then(|| id.to_string()),
        commit_date: None,
        ..shown.clone()
    };
    bridge
        .update_task_checked(shown, &edited)
        .map_err(|err| match &err.current {
            Some(now) => {
                let now = match &now.commit_id {
                    Some(id) => format!("linked commit {}", short_commit(id)),
                    None => "unlinked the commit".to_string(),
                };
                let message = format!("Another program has {now} meanwhile. Nothing was changed.");
                BridgeError::local("conflict", message)
            }
            None => err,
        })
}

/// The rows Commit and Committed.
pub struct CommitRows {
    pub commit: gtk::Box,
    pub committed: gtk::Box,
    hash: gtk::Label,
    date: gtk::Label,
    /// A plus without a commit, and three dots with one.
    open: gtk::MenuButton,
    linked: Cell<bool>,
    pages: gtk::Stack,
    copy: gtk::Button,
    change: gtk::Button,
    unlink: gtk::Button,
    heading: gtk::Label,
    field: gtk::Entry,
    link: gtk::Button,
    sign: gtk::Label,
    problem: gtk::Label,
    set_up: gtk::Button,
}

const MENU: &str = "menu";
const FORM: &str = "form";
/// Without a repository there is nowhere to look for a commit.
const NO_REPOSITORY: &str = "no repository";

impl CommitRows {
    pub fn new() -> Self {
        let menu = vbox(0);
        let item = |text| {
            let item = widgets::menu_item(None, text);
            menu.append(&item);
            item
        };
        let (copy, change, unlink) = (item("Copy full ID"), item("Change…"), item("Unlink"));

        let form = widgets::form("");
        let heading = form.first_child().and_downcast().expect("form's heading");
        let field = widgets::entry("Short or full hash", "Commit ID");
        field.add_css_class("bb-mono");
        field.set_hexpand(true);
        let link = widgets::text_button("Link", "bb-primary");
        link.set_valign(gtk::Align::Center);
        let line = hbox(8);
        line.append(&field);
        line.append(&link);
        form.append(&line);
        let problem = widgets::problem();
        form.append(&problem);
        let sign = widgets::sign();
        form.append(&sign);

        let missing = widgets::form("Link a commit");
        let why = "This project has no Git repository on this computer yet.";
        let why = widgets::paragraph(why, "bb-form-text");
        why.set_max_width_chars(34);
        missing.append(&why);
        let set_up = widgets::text_button("Git repository…", "bb-primary");
        set_up.set_halign(gtk::Align::Start);
        missing.append(&set_up);

        let pages = gtk::Stack::new();
        pages.set_vhomogeneous(false);
        pages.set_hhomogeneous(false);
        pages.add_named(&menu, Some(MENU));
        pages.add_named(&form, Some(FORM));
        pages.add_named(&missing, Some(NO_REPOSITORY));
        let open = widgets::popover_button(&icons::icon(Icon::Plus), "bb-icon-button", &pages);

        let hash = label("", "bb-chip");
        hash.add_css_class("bb-commit");
        hash.set_valign(gtk::Align::Center);
        let value = hbox(6);
        value.append(&hash);
        value.append(&open);
        let date = label("", "bb-committed");
        Self {
            commit: property(Icon::Commit, "Commit", &value),
            committed: property(Icon::Clock, "Committed", &date),
            hash,
            date,
            open,
            linked: Cell::new(true),
            pages,
            copy,
            change,
            unlink,
            heading,
            field,
            link,
            sign,
            problem,
            set_up,
        }
    }

    pub fn show(&self, task: &Task) {
        let (id, date) = (task.commit_id.as_deref(), task.commit_date.as_deref());
        self.hash.set_visible(id.is_some());
        self.hash
            .set_text(&id.map(short_commit).unwrap_or_default());
        self.hash.set_tooltip_text(id);
        self.committed.set_visible(date.is_some());
        self.date
            .set_text(&date.map(commit_time).unwrap_or_default());
        self.date.set_tooltip_text(date);
        if self.linked.replace(id.is_some()) != id.is_some() || self.open.tooltip_text().is_none() {
            let (icon, name) = match id {
                Some(_) => (Icon::Dots, "Commit menu"),
                None => (Icon::Plus, "Link a commit"),
            };
            self.open.set_child(Some(&icons::icon(icon)));
            icons::name_control(&self.open, name);
        }
    }

    fn typed(&self) -> String {
        self.field.text().trim().to_string()
    }

    fn is_open(&self) -> bool {
        self.open.popover().is_some_and(|it| it.is_mapped())
    }

    fn show_problem(&self, why: &str) {
        self.problem.set_text(why);
        self.problem.set_visible(!why.is_empty());
    }

    fn show_form(&self, content: &Content) {
        let page = match content.repository.is_empty() {
            true => NO_REPOSITORY,
            false => FORM,
        };
        self.heading.set_text(match content.task.commit_id {
            Some(_) => "Change the commit",
            None => "Link a commit",
        });
        self.pages.set_visible_child_name(page);
        match page {
            FORM => self.field.grab_focus(),
            _ => self.set_up.grab_focus(),
        };
    }
}

impl App {
    pub fn connect_commit(self: &Rc<Self>, parts: &Rc<Parts>) {
        let rows = &parts.commit;
        // The handlers go with the widgets, so they must not hold on to `parts`.
        let with_parts = |act: fn(&Rc<Self>, &Rc<Parts>)| {
            let (app, parts) = (Rc::clone(self), Rc::downgrade(parts));
            move || {
                if let Some(parts) = parts.upgrade() {
                    act(&app, &parts);
                }
            }
        };
        if let Some(popover) = rows.open.popover() {
            let show = with_parts(|_, parts| {
                parts.commit.show_problem("");
                match parts.commit.linked.get() {
                    true => parts.commit.pages.set_visible_child_name(MENU),
                    false => parts.commit.show_form(&parts.content.borrow()),
                }
            });
            popover.connect_show(move |_| show());
            self.show_signs_after(&popover);
        }
        let copy = with_parts(|app, parts| {
            parts.commit.open.popdown();
            if let Some(id) = &parts.content.borrow().task.commit_id {
                app.window.clipboard().set_text(id);
                app.announce("Copied");
            }
        });
        rows.copy.connect_clicked(move |_| copy());
        let change = with_parts(|_, parts| parts.commit.show_form(&parts.content.borrow()));
        rows.change.connect_clicked(move |_| change());
        let unlink = with_parts(|app, parts| {
            parts.commit.open.popdown();
            app.link_commit(parts, String::new());
        });
        rows.unlink.connect_clicked(move |_| unlink());
        let submit = with_parts(|app, parts| app.submit_commit(parts));
        let submit = Rc::new(submit);
        let activate = Rc::clone(&submit);
        rows.field.connect_activate(move |_| activate());
        rows.link.connect_clicked(move |_| submit());
        let set_up = with_parts(|app, parts| {
            parts.commit.open.popdown();
            app.open_repository_form();
        });
        rows.set_up.connect_clicked(move |_| set_up());
        let clear = with_parts(|_, parts| parts.commit.show_problem(""));
        rows.field.connect_changed(move |_| clear());
    }

    fn submit_commit(self: &Rc<Self>, parts: &Rc<Parts>) {
        let id = parts.commit.typed();
        if id.is_empty() {
            parts.commit.show_problem("Enter the ID of a commit.");
            self.announce("Enter the ID of a commit.");
            parts.commit.field.grab_focus();
        } else {
            self.link_commit(parts, id);
        }
    }

    /// Links the open task to this commit, or to none, unless its commit is being changed already.
    fn link_commit(self: &Rc<Self>, parts: &Rc<Parts>, id: String) {
        let content = parts.content.borrow().clone();
        if self.is_asked(&content.task.id, |what| matches!(what, What::Commit(_))) {
            return;
        }
        let Some(request) = self.request(&content, What::Commit(id.clone())) else {
            return;
        };
        let (doing, done, item, place) = match id.is_empty() {
            true => (
                "Unlinking the commit",
                "unlinked from its commit",
                "Unlink the commit".to_string(),
                SignAt::Task(request.task_id.clone()),
            ),
            false => (
                "Looking for the commit",
                "linked",
                format!("Link commit {}", shown(&id, 64)),
                SignAt::Label(parts.commit.sign.clone()),
            ),
        };
        let underway = self.underway(Some((request.name.clone(), item)), place);
        let underway = match id.is_empty() {
            true => underway,
            false => underway.asking_git(),
        };
        let app = Rc::clone(self);
        glib::spawn_future_local(async move {
            let (seen, wanted) = (content.task, id.clone());
            let job = move |bridge: &Bridge| link(bridge, &seen, &wanted);
            let answer = underway.write(doing, job).await;
            app.request_over(&request);
            let parts = app.panel.open(&request.task_id);
            let rows = parts.as_ref().map(|parts| &parts.commit);
            match answer {
                Ok(task) => {
                    // Unless something else is typed there by now.
                    if let Some(rows) = rows.filter(|rows| !id.is_empty() && rows.typed() == id) {
                        rows.field.set_text("");
                        rows.open.popdown();
                    }
                    app.refreshed().await;
                    app.announce(&match &task.commit_id {
                        Some(id) => format!("Commit {} linked", short_commit(id)),
                        None => "Commit unlinked".to_string(),
                    });
                }
                Err(err) => {
                    let why = match err.kind.as_str() {
                        "conflict" => err.message.clone(),
                        _ => format_bridge_error(&err),
                    };
                    // What the form was opened for is no longer so. The text stays in it.
                    let outdated = err.kind == "conflict" || err.kind == "not_found";
                    match rows.filter(|rows| rows.is_open() && !id.is_empty()) {
                        Some(rows) if !outdated && !app.closing.get() => {
                            rows.show_problem(&why);
                            app.announce(&why);
                            rows.field.grab_focus();
                            return;
                        }
                        Some(rows) => rows.open.popdown(),
                        None => {}
                    }
                    app.refresh();
                    app.not_done(&request, done, &why);
                }
            }
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::draft::{self, Edit};
    use crate::state::BoardState;

    const COMMIT: &str = "43a191b0c0ffee43a191b0c0ffee43a191b0c0ff";

    fn board() -> (Bridge, Task) {
        let bridge = Bridge::open("").unwrap();
        let project = bridge.create_project("Commits", None).unwrap();
        let lanes = bridge.lanes(&project.id).unwrap();
        let task = bridge.create_task(&lanes[1].id, "Ship", false).unwrap();
        (bridge, task)
    }

    fn run(folder: &str, script: &str) {
        let done = std::process::Command::new("sh")
            .args(["-ec", script, "sh", folder])
            .env("GIT_CONFIG_GLOBAL", "/dev/null")
            .status();
        assert!(done.unwrap().success());
    }

    #[test]
    fn a_commit_is_linked_at_once_and_leaves_the_edits() {
        let (bridge, task) = board();
        let folder =
            std::env::temp_dir().join(format!("bloody-board-commits-{}", std::process::id()));
        let folder = folder.to_str().unwrap();
        run(
            folder,
            "mkdir \"$1\"; cd \"$1\"; git init -q .; for n in 1 2; do
             GIT_COMMITTER_DATE='2026-12-06T10:00:00+0200' git -c user.name=T -c user.email=t@example.com \
             commit -q --allow-empty -m $n; git rev-parse HEAD > $n; done",
        );
        let id = |n: u8| std::fs::read_to_string(format!("{folder}/{n}")).unwrap();
        let (first, second) = (id(1).trim().to_string(), id(2).trim().to_string());

        assert_eq!(
            link(&bridge, &task, &first).unwrap_err().kind,
            "invalid_input"
        );
        assert_eq!(bridge.project_repository(&task.project_id).unwrap(), "");
        bridge
            .set_project_repository(&task.project_id, folder)
            .unwrap();
        let mut state = BoardState::default();
        state.refresh_from(&bridge).unwrap();
        assert_eq!(state.repository, folder);

        let mut edit = Edit::of(&task);
        edit.draft.title = "Ship it".to_string();
        let linked = link(&bridge, &task, &first[..8]).unwrap();
        assert_eq!(linked.commit_id.as_deref(), Some(first.as_str()));
        assert_eq!(
            linked.commit_date.as_deref(),
            Some("2026-12-06T10:00:00+02:00")
        );
        assert!(edit.conflicts(&linked).is_empty());
        let saved = draft::save(&bridge, &task.id, &edit).unwrap();
        assert_eq!(
            (saved.title.as_str(), &saved.commit_id),
            ("Ship it", &linked.commit_id)
        );

        // The one that was shown is not there any more.
        let shown = Task {
            commit_id: None,
            commit_date: None,
            ..saved.clone()
        };
        let err = link(&bridge, &shown, &second).unwrap_err();
        let why = format!(
            "Another program has linked commit {} meanwhile. Nothing was changed.",
            short_commit(&first)
        );
        assert_eq!(
            (err.kind.as_str(), err.message.as_str()),
            ("conflict", why.as_str())
        );
        let none = link(&bridge, &saved, "").unwrap();
        assert_eq!((none.commit_id, none.commit_date), (None, None));
        let gone = link(&bridge, &saved, &second).unwrap_err();
        assert!(gone.message.contains("has unlinked the commit meanwhile"));
        bridge.set_project_repository(&task.project_id, "").unwrap();
        assert_eq!(bridge.project_repository(&task.project_id).unwrap(), "");
        std::fs::remove_dir_all(folder).unwrap();
    }

    #[test]
    fn the_time_of_a_commit_is_shown_like_other_times() {
        let shown = commit_time("2026-12-06T10:00:00+02:00");
        assert_eq!(shown, commit_time("2026-12-06T08:00:00+00:00"));
        assert!(shown.contains(", 2026 at "), "{shown}");
        assert_eq!(commit_time("soon"), "soon");
        assert_eq!(short_commit(COMMIT), "43a191b");
    }
}
