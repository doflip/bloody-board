//! What is under way: the changes that the core has not answered yet, and how the window says so.

use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::time::Duration;

use futures_channel::oneshot;
use gtk::glib;
use gtk::prelude::*;
use gtk4 as gtk;

use crate::bridge::{Bridge, BridgeError};
use crate::ui::App;

/// Most answers come sooner, and then nothing is shown.
pub const NOTICEABLE: Duration = Duration::from_millis(300);
/// By then only a lock can be the reason, or Git.
const LONG: Duration = Duration::from_millis(1500);
const LOCKED: &str = "Another program is using the data file.";

/// Says what the app waits for, until it is dropped.
pub struct Waiting {
    timer: Rc<Cell<Option<glib::SourceId>>>,
    say: Rc<dyn Fn(&str)>,
}

impl Waiting {
    /// `say` gets the words to show, and nothing at the end.
    pub fn new(doing: &str, say: impl Fn(&str) + 'static) -> Self {
        Self::because(doing, || LOCKED, say)
    }

    /// `why` is asked for the reason once it takes long.
    pub fn because(
        doing: &str,
        why: impl Fn() -> &'static str + 'static,
        say: impl Fn(&str) + 'static,
    ) -> Self {
        let timer = Rc::new(Cell::new(None));
        let say: Rc<dyn Fn(&str)> = Rc::new(say);
        let (words, next, tell) = (format!("{doing}…"), Rc::clone(&timer), Rc::clone(&say));
        let first = glib::timeout_add_local_once(NOTICEABLE, move || {
            tell(&words);
            let fired = Rc::clone(&next);
            let second = glib::timeout_add_local_once(LONG - NOTICEABLE, move || {
                fired.take();
                tell(&format!("{words} {}", why()));
            });
            next.set(Some(second));
        });
        timer.set(Some(first));
        Self { timer, say }
    }
}

impl Drop for Waiting {
    fn drop(&mut self) {
        if let Some(timer) = self.timer.take() {
            timer.remove();
        }
        (self.say)("");
    }
}

/// Where the window says that it waits for a change.
#[derive(Clone)]
pub enum SignAt {
    /// At the foot of this task's panel.
    Task(String),
    /// Beside the button that was pressed.
    Label(gtk::Label),
}

struct Change {
    /// What it changes and how, for the question on closing. A save has none, because the edits are
    /// listed there anyway.
    item: Option<(String, String)>,
    place: SignAt,
    sign: RefCell<String>,
    asks_git: Cell<bool>,
}

/// The changes that are not over yet.
#[derive(Default)]
pub struct Changes {
    list: RefCell<Vec<Rc<Change>>>,
    waiting: RefCell<Vec<oneshot::Sender<()>>>,
}

/// One change, from the click to the moment when its result is shown.
pub struct Underway {
    app: Rc<App>,
    change: Rc<Change>,
}

impl Underway {
    /// Says that the core has to ask Git for this one. All changes after it wait for that too.
    pub fn asking_git(self) -> Self {
        self.change.asks_git.set(true);
        self
    }

    /// Has the core write something and returns its answer. If that takes long, the window says so.
    /// An error that was shown before gives way to that, or to the success.
    pub async fn write<T, E, J>(&self, doing: &str, job: J) -> Result<T, E>
    where
        J: FnOnce(&Bridge) -> Result<T, E> + Send + 'static,
        T: Send + 'static,
        E: From<BridgeError> + Send + 'static,
    {
        let past = self.app.state.borrow().error.clone();
        let withdraw = move |app: &App| {
            if let Some(past) = &past {
                app.withdraw_error(past);
            }
        };
        let say = {
            let (app, change) = (Rc::clone(&self.app), Rc::clone(&self.change));
            let withdraw = withdraw.clone();
            move |words: &str| {
                if !words.is_empty() {
                    withdraw(&app);
                    app.announce(words);
                }
                change.sign.replace(words.to_string());
                app.show_signs();
            }
        };
        let app = Rc::clone(&self.app);
        let waiting = Waiting::because(doing, move || app.why_changes_wait(), say);
        let answer = self.app.core.write(job).await;
        drop(waiting);
        if answer.is_ok() {
            withdraw(&self.app);
        }
        answer
    }
}

impl Drop for Underway {
    fn drop(&mut self) {
        let changes = &self.app.changes;
        let mut list = changes.list.borrow_mut();
        list.retain(|change| !Rc::ptr_eq(change, &self.change));
        if list.is_empty() {
            changes.waiting.take();
        }
    }
}

impl App {
    /// Registers a change. Closing the window waits until the result is dropped.
    pub fn underway(self: &Rc<Self>, item: Option<(String, String)>, place: SignAt) -> Underway {
        let change = Rc::new(Change {
            item,
            place,
            sign: RefCell::default(),
            asks_git: Cell::new(false),
        });
        self.changes.list.borrow_mut().push(Rc::clone(&change));
        Underway {
            app: Rc::clone(self),
            change,
        }
    }

    pub fn why_changes_wait(&self) -> &'static str {
        match self
            .changes
            .list
            .borrow()
            .iter()
            .any(|it| it.asks_git.get())
        {
            true => "Git or another program is still busy.",
            false => LOCKED,
        }
    }

    pub fn is_changing(&self) -> bool {
        !self.changes.list.borrow().is_empty()
    }

    pub fn is_changing_at(&self, label: &gtk::Label) -> bool {
        let here = |change: &Rc<Change>| matches!(&change.place, SignAt::Label(l) if l == label);
        self.changes.list.borrow().iter().any(here)
    }

    /// The changes under way that are not edits of a task, by what they change and how.
    pub fn changing_items(&self) -> Vec<(String, String)> {
        let list = self.changes.list.borrow();
        list.iter().filter_map(|each| each.item.clone()).collect()
    }

    /// Waits until no change is under way.
    pub async fn changes_over(&self) {
        while self.is_changing() {
            let (over, wait) = oneshot::channel();
            self.changes.waiting.borrow_mut().push(over);
            let _ = wait.await;
        }
    }

    /// Moves the sign of a form in this popover to the header when the popover closes.
    pub fn show_signs_after(self: &Rc<Self>, popover: &gtk::Popover) {
        let app = Rc::downgrade(self);
        popover.connect_closed(move |_| {
            if let Some(app) = app.upgrade() {
                glib::idle_add_local_once(move || app.show_signs());
            }
        });
    }

    /// Shows each sign in its place, or in the header if its place can't be seen.
    pub fn show_signs(&self) {
        let open = self.panel.parts().map(|parts| parts.task_id());
        let (mut foot, mut header) = (String::new(), self.opening.borrow().clone());
        let mut labels: Vec<(&gtk::Label, String)> = Vec::new();
        let list = self.changes.list.borrow();
        for change in list.iter() {
            // The oldest one that has something to say goes first.
            let place = match &change.place {
                SignAt::Task(id) if open.as_ref() == Some(id) => &mut foot,
                SignAt::Label(label) if label.parent().is_some_and(|parent| parent.is_mapped()) => {
                    let known = labels.iter().position(|(each, _)| *each == label);
                    let at = known.unwrap_or(labels.len());
                    if at == labels.len() {
                        labels.push((label, String::new()));
                    }
                    &mut labels[at].1
                }
                _ => &mut header,
            };
            if place.is_empty() {
                place.clone_from(&change.sign.borrow());
            }
        }
        for (label, words) in labels {
            show_sign(label, &words);
        }
        show_sign(&self.header_sign, &header);
        self.show_foot(&foot);
    }
}

/// A line that is only there while it says something.
pub fn show_sign(label: &gtk::Label, words: &str) {
    label.set_text(words);
    label.set_visible(!words.is_empty());
}
