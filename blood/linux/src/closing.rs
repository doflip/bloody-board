//! The question about unsaved text when the window is closed.

use std::cell::Cell;
use std::rc::Rc;

use gtk::prelude::*;
use gtk::{accessible, gdk, glib};
use gtk4 as gtk;

use crate::draft::list_fields;
use crate::icons::{self, Icon};
use crate::links_tab::TypedLink;
use crate::panel::Kept;
use crate::ui::App;
use crate::waiting::{NOTICEABLE, Waiting, show_sign};
use crate::widgets::{self, hbox, label, spacer, vbox};

impl App {
    pub fn ask_before_closing(self: &Rc<Self>) {
        let app = Rc::clone(self);
        self.window.connect_close_request(move |_| {
            if app.unsaved_items().is_empty() && !app.is_changing() {
                return glib::Propagation::Proceed;
            }
            if !app.closing.replace(true) {
                let app = Rc::clone(&app);
                glib::spawn_future_local(async move { app.close_or_ask().await });
            }
            glib::Propagation::Stop
        });
    }

    async fn close_or_ask(self: &Rc<Self>) {
        // What was saved a moment before is no reason for a question.
        let before = self.state.borrow().error.clone();
        let _ = glib::future_with_timeout(NOTICEABLE, self.changes_over()).await;
        let unsaved = self.unsaved_items();
        if unsaved.is_empty() && !self.is_changing() {
            self.close_unless_failed(before);
        } else {
            self.show_question(&unsaved);
        }
    }

    /// Closes the window, unless a change that it waited for has failed since the error was `before`.
    /// The window says why, and closes when it is asked again.
    fn close_unless_failed(&self, before: Option<String>) {
        let error = self.state.borrow().error.clone();
        if error.is_some() && error != before {
            self.closing.set(false);
        } else {
            self.window.destroy();
        }
    }

    /// What would be lost, one line each.
    fn unsaved_items(&self) -> Vec<(String, String)> {
        let edits = self.unsaved_edits();
        let edits = edits
            .iter()
            .map(|kept| (kept.content.task_name(), list_fields(&kept.edit.unsaved())));
        let titles = self.typed_titles().into_iter();
        let titles = titles.filter(|title| !title.is_empty());
        let titles = titles.chain(self.unsent_titles());
        let links = self.typed_links().into_iter();
        edits
            .chain(titles.map(|title| ("New work item".to_string(), title)))
            .chain(links.map(|link| (link.content.task_name(), link.sentence())))
            .chain(self.changing_items())
            .collect()
    }

    /// Whether everything that would be lost is being saved right now.
    fn is_saving_everything(&self) -> bool {
        let edits = self.unsaved_edits();
        self.is_changing()
            && self.typed_titles().iter().all(String::is_empty)
            && self.unsent_titles().is_empty()
            && self.typed_links().is_empty()
            && edits.iter().all(|kept| self.panel.is_saving(kept))
    }

    fn show_question(self: &Rc<Self>, unsaved: &[(String, String)]) {
        self.close_search();
        let dialog = gtk::Window::builder()
            .transient_for(&self.window)
            .modal(true)
            .resizable(false)
            .title("Not saved")
            .build();
        dialog.add_css_class("bb-question");
        let content = vbox(12);
        content.add_css_class("bb-question-content");
        let head = hbox(8);
        let icon = icons::icon(Icon::Alert);
        icon.add_css_class("bb-notice-word");
        head.append(&icon);
        head.append(&label("Save before closing?", "bb-question-title"));
        content.append(&head);
        let list = vbox(8);
        for (name, what) in unsaved {
            let item = vbox(1);
            item.append(&label(name, "bb-question-item"));
            item.append(&label(what, "bb-question-detail"));
            list.append(&item);
        }
        let scroll = gtk::ScrolledWindow::builder()
            .hscrollbar_policy(gtk::PolicyType::Never)
            .propagate_natural_height(true)
            .max_content_height(280)
            .child(&list)
            .build();
        content.append(&scroll);

        let save = widgets::text_button("Save", "bb-primary");
        let discard = widgets::text_button("Discard", "bb-secondary");
        let cancel = widgets::text_button("Cancel", "bb-secondary");
        discard.set_tooltip_text(Some("Close and lose what is listed here"));
        let foot = hbox(8);
        foot.append(&discard);
        foot.append(&spacer());
        foot.append(&cancel);
        foot.append(&save);
        content.append(&foot);
        let sign = widgets::sign();
        content.append(&sign);
        dialog.set_child(Some(&content));

        let names: Vec<&str> = unsaved.iter().map(|(name, _)| name.as_str()).collect();
        let summary = format!("Save before closing? Not saved: {}", names.join(", "));
        dialog.update_property(&[accessible::Property::Label(&summary)]);

        let keys = gtk::EventControllerKey::new();
        let window = dialog.downgrade();
        keys.connect_key_pressed(move |_, key, _, _| {
            if key == gdk::Key::Escape {
                if let Some(window) = window.upgrade() {
                    window.close();
                }
                return glib::Propagation::Stop;
            }
            glib::Propagation::Proceed
        });
        dialog.add_controller(keys);
        let window = dialog.downgrade();
        cancel.connect_clicked(move |_| {
            if let Some(window) = window.upgrade() {
                window.close();
            }
        });
        let (app, window) = (Rc::clone(self), dialog.downgrade());
        discard.connect_clicked(move |_| {
            if let Some(window) = window.upgrade() {
                window.close();
            }
            app.window.destroy();
        });
        let (app, window) = (Rc::clone(self), dialog.downgrade());
        let started = Cell::new(false);
        save.connect_clicked(move |_| {
            if let Some(window) = window.upgrade().filter(|_| !started.replace(true)) {
                let (app, sign) = (Rc::clone(&app), sign.clone());
                glib::spawn_future_local(async move { app.save_and_close(&window, sign).await });
            }
        });
        let app = Rc::clone(self);
        dialog.connect_close_request(move |_| {
            app.closing.set(false);
            glib::Propagation::Proceed
        });
        dialog.present();
        save.grab_focus();
        if self.is_saving_everything() {
            // That is what the person wants, so there is nothing to ask but to wait.
            save.emit_clicked();
        }
    }

    async fn save_and_close(self: &Rc<Self>, question: &gtk::Window, sign: gtk::Label) {
        let app = Rc::clone(self);
        let why = {
            let app = Rc::clone(self);
            move || app.why_changes_wait()
        };
        let waiting = Waiting::because("Saving", why, move |words| {
            show_sign(&sign, words);
            if !words.is_empty() {
                app.announce(words);
            }
        });
        let before = self.state.borrow().error.clone();
        self.save_everything();
        self.changes_over().await;
        drop(waiting);
        if !question.is_visible() {
            // Cancelled. What could not be saved has been reported.
            return;
        }
        question.close();
        if self.unsaved_items().is_empty() && !self.is_changing() {
            self.close_unless_failed(before);
        } else {
            self.show_first_unsaved().await;
        }
    }

    fn save_everything(self: &Rc<Self>) {
        let [form, composer] = self.typed_titles();
        if !form.is_empty() {
            self.submit_task_form();
        }
        if !composer.is_empty() {
            self.submit_composer();
        }
        while self.retry_unsent() {}
        for link in self.typed_links() {
            self.add_link(link, None);
        }
        let open = self.panel.parts().map(|parts| parts.task_id());
        for kept in self.unsaved_edits() {
            if open.as_deref() == Some(kept.task_id()) {
                self.save_task();
            } else if !kept.is_gone() {
                // The core would still save to a task in an archived project, out of sight.
                self.save(&kept, false);
            }
        }
    }

    /// Opens the first thing that could not be saved, with the reason.
    async fn show_first_unsaved(self: &Rc<Self>) {
        let error = self.state.borrow().error.clone();
        if let Some(kept) = self.unsaved_edits().first() {
            if self
                .panel
                .parts()
                .is_none_or(|open| open.task_id() != kept.task_id())
            {
                self.open_kept(kept).await;
            }
            if let Some(failure) = kept.failure() {
                self.set_error(failure);
            }
        } else if let Some(link) = self.typed_links().first() {
            self.open_typed_link(link).await;
            if let Some(error) = &error {
                self.set_error(error.as_str());
            }
        }
        if self.typed_titles().iter().any(|title| !title.is_empty()) {
            if !self.typed_titles()[0].is_empty() {
                self.open_task_form();
            }
            if let Some(error) = error {
                self.set_error(error);
            }
        }
    }

    /// Opens the Links tab with what is typed there, if its task is still on a board.
    async fn open_typed_link(self: &Rc<Self>, link: &TypedLink) {
        let place = link.content.whereabouts();
        if self.panel.open(&place.task_id).is_none() {
            self.open_project(&place.project_id);
            self.refreshed().await;
            let state = self.state.borrow();
            let there = state.tasks.iter().any(|task| task.id == place.task_id);
            drop(state);
            if there {
                self.open_task(&place.task_id);
            }
        }
        if let Some(parts) = self.panel.open(&place.task_id) {
            parts.show_links();
        }
    }

    /// Opens the task that these edits belong to, on its board or without one.
    async fn open_kept(self: &Rc<Self>, kept: &Kept) {
        self.open_project(kept.project_id());
        self.refreshed().await;
        let gone = |now: &Kept| now.task_id() == kept.task_id() && now.is_gone();
        if self.unsaved_edits().iter().any(gone) {
            self.open_gone_task(kept).await;
        } else {
            self.open_task(kept.task_id());
        }
    }
}
