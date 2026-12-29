//! The question about unsaved text when the window is closed.

use std::rc::Rc;

use gtk::prelude::*;
use gtk::{accessible, gdk, glib};
use gtk4 as gtk;

use crate::draft::{self, NotSaved, list_fields};
use crate::icons::{self, Icon};
use crate::panel::Kept;
use crate::state::format_bridge_error;
use crate::ui::App;
use crate::widgets::{self, hbox, label, spacer, vbox};

impl App {
    pub fn ask_before_closing(self: &Rc<Self>) {
        let app = Rc::clone(self);
        self.window.connect_close_request(move |_| {
            let unsaved = app.unsaved_items();
            if unsaved.is_empty() {
                return glib::Propagation::Proceed;
            }
            if !app.closing.replace(true) {
                app.show_question(&unsaved);
            }
            glib::Propagation::Stop
        });
    }

    /// What would be lost, one line each.
    fn unsaved_items(&self) -> Vec<(String, String)> {
        let edits = self.unsaved_edits();
        let edits = edits
            .iter()
            .map(|kept| (kept.task_name(), list_fields(&kept.edit.unsaved())));
        let titles = self.typed_titles().into_iter();
        let titles = titles.filter(|title| !title.is_empty());
        edits
            .chain(titles.map(|title| ("New work item".to_string(), title)))
            .collect()
    }

    fn show_question(self: &Rc<Self>, unsaved: &[(String, String)]) {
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
        save.connect_clicked(move |_| {
            if let Some(window) = window.upgrade() {
                window.close();
            }
            if app.save_everything() {
                app.window.destroy();
            }
        });
        let app = Rc::clone(self);
        dialog.connect_close_request(move |_| {
            app.closing.set(false);
            glib::Propagation::Proceed
        });
        dialog.present();
        save.grab_focus();
    }

    /// Returns false if something could not be saved. Then the first such thing is open, with the
    /// reason.
    fn save_everything(self: &Rc<Self>) -> bool {
        let [form, composer] = self.typed_titles();
        let form_failed = !form.is_empty() && self.create_from_form().is_none();
        let mut refusal = form_failed.then(|| self.state.borrow().error.clone());
        if !composer.is_empty() && self.create_from_composer().is_none() && refusal.is_none() {
            refusal = Some(self.state.borrow().error.clone());
        }

        let open = self.panel.parts().map(|parts| parts.task_id());
        let mut failed = false;
        for kept in self.unsaved_edits() {
            let id = kept.task_id();
            if open.as_deref() == Some(id) {
                failed |= !self.save_task();
                continue;
            }
            if kept.is_gone() {
                // The core would still save to a task in an archived project, out of sight.
                if !failed {
                    failed = true;
                    self.open_kept(&kept);
                }
                continue;
            }
            let Some(bridge) = self.bridge_or_error() else {
                return false;
            };
            match draft::save(bridge, id, &kept.edit) {
                Ok(_) => self.forget_edits(id),
                Err(refused) if !failed => {
                    failed = true;
                    self.open_kept(&kept);
                    if let NotSaved::Failed(err) = refused {
                        self.set_error(format_bridge_error(&err));
                    }
                }
                Err(_) => (),
            }
        }
        if !failed && refusal.is_none() {
            return true;
        }
        // The cards of what was saved.
        self.refresh();
        if let Some(refusal) = refusal {
            if form_failed {
                self.open_task_form();
            }
            if let Some(message) = refusal {
                self.set_error(message);
            }
        }
        false
    }

    /// Opens the task that these edits belong to, on its board or without one.
    fn open_kept(self: &Rc<Self>, kept: &Kept) {
        self.open_project(kept.project_id());
        let gone = |now: &Kept| now.task_id() == kept.task_id() && now.is_gone();
        if self.unsaved_edits().iter().any(gone) {
            self.open_gone_task(kept.task_id());
        } else {
            self.open_task(kept.task_id());
        }
    }
}
