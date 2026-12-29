//! The Git repository of a project: a page of the project's menu. The path stays on this computer.

use std::cell::RefCell;
use std::rc::Rc;

use gtk::prelude::*;
use gtk::{gio, glib};
use gtk4 as gtk;

use crate::bridge::Bridge;
use crate::icons::Icon;
use crate::state::format_bridge_error;
use crate::ui::App;
use crate::waiting::SignAt;
use crate::widgets::{self, hbox, spacer};

pub struct RepositoryForm {
    pub root: gtk::Box,
    /// Opens the form.
    pub item: gtk::Button,
    path: gtk::Entry,
    choose: gtk::Button,
    unlink: gtk::Button,
    save: gtk::Button,
    sign: gtk::Label,
    problem: gtk::Label,
    /// The project that the form was filled for, and its stored path at that time.
    filled: RefCell<(String, String)>,
}

pub const PAGE: &str = "repository";

impl RepositoryForm {
    pub fn new() -> Self {
        let item = widgets::menu_item(Some(Icon::Commit), "Git repository…");
        let root = widgets::form("Git repository");
        let path = widgets::entry("Folder on this computer", "Folder of the Git repository");
        path.set_width_chars(36);
        root.append(&path);
        let problem = widgets::problem();
        problem.set_max_width_chars(42);
        root.append(&problem);
        let about = "The path stays on this computer. No export has it.";
        let about = widgets::paragraph(about, "bb-form-text");
        about.set_max_width_chars(42);
        root.append(&about);
        let foot = hbox(8);
        let choose = widgets::text_button("Choose folder…", "bb-secondary");
        let unlink = widgets::text_button("Unlink", "bb-secondary");
        let save = widgets::text_button("Save", "bb-primary");
        foot.append(&choose);
        foot.append(&spacer());
        foot.append(&unlink);
        foot.append(&save);
        root.append(&foot);
        let sign = widgets::sign();
        root.append(&sign);
        Self {
            root,
            item,
            path,
            choose,
            unlink,
            save,
            sign,
            problem,
            filled: RefCell::default(),
        }
    }

    /// Fills in the stored path. What was typed for the same project stays.
    fn fill(&self, project_id: &str, stored: &str) {
        let (id, before) = self.filled.replace((project_id.into(), stored.into()));
        if id != project_id || self.path.text() == before {
            self.path.set_text(stored);
        }
        self.unlink.set_visible(!stored.is_empty());
        self.show_problem("");
    }

    fn show_problem(&self, why: &str) {
        self.problem.set_text(why);
        self.problem.set_visible(!why.is_empty());
    }
}

/// The folder to begin with: the one that is typed, or the one above it that exists.
fn folder_near(typed: &str) -> Option<gio::File> {
    let typed = std::path::Path::new(typed.trim());
    let mut folders = typed.ancestors().filter(|_| typed.is_absolute());
    folders.find(|path| path.is_dir()).map(gio::File::for_path)
}

impl App {
    pub fn connect_repository(self: &Rc<Self>) {
        let form = &self.header.repository;
        let app = Rc::clone(self);
        form.item
            .connect_clicked(move |_| app.show_repository_page());
        let app = Rc::clone(self);
        form.choose.connect_clicked(move |_| app.choose_folder());
        let app = Rc::clone(self);
        form.unlink
            .connect_clicked(move |_| app.set_repository(String::new()));
        let app = Rc::clone(self);
        form.save.connect_clicked(move |_| app.submit_repository());
        let app = Rc::clone(self);
        form.path.connect_activate(move |_| app.submit_repository());
        let app = Rc::clone(self);
        form.path
            .connect_changed(move |_| app.header.repository.show_problem(""));
    }

    /// Opens the project's menu at the form.
    pub fn open_repository_form(self: &Rc<Self>) {
        self.header.menu.popup();
        self.show_repository_page();
    }

    fn show_repository_page(self: &Rc<Self>) {
        let state = self.state.borrow();
        let Some(project_id) = &state.selected_project_id else {
            return;
        };
        let form = &self.header.repository;
        form.fill(project_id, &state.repository);
        self.header.menu_pages.set_visible_child_name(PAGE);
        form.path.grab_focus();
    }

    /// Lets the person choose the folder in a dialog. The menu would close behind it, so it opens again
    /// afterwards.
    fn choose_folder(self: &Rc<Self>) {
        let form = &self.header.repository;
        let project_id = self.state.borrow().selected_project_id.clone();
        let dialog = gtk::FileDialog::builder()
            .title("Choose the Git repository")
            .accept_label("Choose")
            .modal(true)
            .build();
        dialog.set_initial_folder(folder_near(&form.path.text()).as_ref());
        self.header.menu.popdown();
        let app = Rc::clone(self);
        glib::spawn_future_local(async move {
            let chosen = dialog.select_folder_future(Some(&app.window)).await;
            if app.state.borrow().selected_project_id != project_id {
                return;
            }
            app.open_repository_form();
            let form = &app.header.repository;
            match chosen.map(|folder| folder.path().and_then(|path| Some(path.to_str()?.into()))) {
                Ok(Some(path)) => {
                    let path: String = path;
                    form.path.set_text(&path);
                    form.save.grab_focus();
                }
                Ok(None) => form.show_problem("The path of this folder can't be used."),
                Err(err) if err.matches(gtk::DialogError::Failed) => {
                    form.show_problem("The folder chooser could not be opened. Type the path.");
                }
                Err(_) => {}
            }
        });
    }

    fn submit_repository(self: &Rc<Self>) {
        let form = &self.header.repository;
        let path = form.path.text().trim().to_string();
        if path.is_empty() && self.state.borrow().repository.is_empty() {
            let why = "Type the path of a folder, or choose one.";
            form.show_problem(why);
            self.announce(why);
            form.path.grab_focus();
        } else {
            self.set_repository(path);
        }
    }

    /// Links the project to this repository, or to none if it is empty.
    fn set_repository(self: &Rc<Self>, path: String) {
        let form = &self.header.repository;
        let project = self.state.borrow().active_project().cloned();
        let Some(project) = project.filter(|_| !self.is_changing_at(&form.sign)) else {
            return;
        };
        let (doing, item, done) = match path.is_empty() {
            true => ("Unlinking", "Unlink the Git repository", "unlinked"),
            false => (
                "Looking for the repository",
                "Link a Git repository",
                "linked",
            ),
        };
        let item = (project.name.clone(), item.to_string());
        let underway = self.underway(Some(item), SignAt::Label(form.sign.clone()));
        let underway = match path.is_empty() {
            true => underway,
            false => underway.asking_git(),
        };
        let app = Rc::clone(self);
        glib::spawn_future_local(async move {
            let (id, sent) = (project.id.clone(), path.clone());
            let job = move |bridge: &Bridge| bridge.set_project_repository(&id, &sent);
            let answer = underway.write(doing, job).await;
            let (form, menu) = (&app.header.repository, &app.header.menu);
            let same = form.filled.borrow().0 == project.id;
            let open = same
                && menu.popover().is_some_and(|popover| popover.is_mapped())
                && app.header.menu_pages.visible_child_name().as_deref() == Some(PAGE);
            match answer {
                Ok(()) => {
                    // The next time the form shows what is stored then.
                    let typed = form.path.text();
                    if same && (path.is_empty() || typed.trim() == path) {
                        form.filled.replace((project.id.clone(), typed.into()));
                        if open {
                            menu.popdown();
                        }
                    }
                    app.refreshed().await;
                    app.announce(&format!("Git repository {done}"));
                }
                Err(err) => {
                    let why = format_bridge_error(&err);
                    if open && !app.closing.get() {
                        form.show_problem(&why);
                        app.announce(&why);
                        form.path.grab_focus();
                    } else {
                        let name = &project.name;
                        app.set_error(format!(
                            "The Git repository of {name} was not {done}. {why}"
                        ));
                    }
                }
            }
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_chooser_begins_at_a_folder_that_exists() {
        let near = |typed: &str| folder_near(typed).and_then(|file| file.path());
        assert_eq!(near(" /usr/no such/folder "), Some("/usr".into()));
        assert_eq!(near("/usr"), Some("/usr".into()));
        assert_eq!(near("usr"), None);
        assert_eq!(near(""), None);
    }
}
