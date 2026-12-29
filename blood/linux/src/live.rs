//! Keeps the window in line with the data file while other programs write to it.
//!
//! There is one way to new data, `App::refresh`: after an action here at once, and otherwise from
//! `App::poll`, which looks for changes by others. It shows the new state through the same `render_*`
//! functions, and each of them changes only the widgets that show something else than before.

use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::time::{Duration, Instant};

use futures_channel::oneshot;
use gtk::prelude::*;
use gtk::{gdk, glib};
use gtk4 as gtk;

use crate::bridge::{Bridge, BridgeError, FileId};
use crate::draft::Gone;
use crate::panel::Whereabouts;
use crate::state::{BoardState, format_bridge_error};
use crate::ui::App;
use crate::waiting::Waiting;
use crate::widgets;
use crate::worker::Rounds;

const POLL: Duration = Duration::from_secs(1);
/// When a refresh has to wait for the person's hands.
const POLL_AGAIN: Duration = Duration::from_millis(150);

/// What a refresh reads.
struct Read {
    state: BoardState,
    /// What happened to the open task, if it is not on that board.
    gone: Option<(String, Gone)>,
}

impl Read {
    fn new(
        bridge: &Bridge,
        project_id: Option<&str>,
        open: Option<Whereabouts>,
    ) -> Result<Option<Self>, BridgeError> {
        let Some(state) = BoardState::read(bridge, project_id)? else {
            return Ok(None);
        };
        let gone = open.filter(|open| !state.tasks.iter().any(|task| task.id == open.task_id));
        let gone = gone.and_then(|open| {
            let found = Gone::find(bridge, &open.task_id, &open.project_id, &open.project_name);
            // If it is there after all, it has just come back, and the next refresh shows it.
            Some((open.task_id, found.ok()?.unwrap_or(Gone::Deleted)))
        });
        Ok(Some(Self { state, gone }))
    }
}

/// What the pointer does. A refresh waits while it is on its way to a click, so that the click
/// lands on what the person saw.
#[derive(Debug, Default)]
struct Hands {
    pressed: Option<Instant>,
    moved: Option<Instant>,
    /// Since when a refresh is waiting for the pointer to rest. Nothing once it is shown.
    waiting: Option<Instant>,
    /// The key that is down, by its code, and whether it has been long enough to repeat.
    key: Option<u32>,
    repeats: bool,
}

impl Hands {
    /// A click comes this soon after the pointer has stopped.
    const REST: Duration = Duration::from_millis(400);
    /// Nobody aims longer than this.
    const PATIENCE: Duration = Duration::from_secs(3);
    /// A longer press is no click, or its end was missed.
    const LONGEST_PRESS: Duration = Duration::from_secs(10);

    fn busy(&mut self, now: Instant) -> bool {
        let within = |since: Option<Instant>, time| since.is_some_and(|since| now - since < time);
        if within(self.pressed, Self::LONGEST_PRESS) {
            return true;
        }
        within(self.moved, Self::REST) && now - *self.waiting.get_or_insert(now) < Self::PATIENCE
    }
}

/// How the data file is doing.
#[derive(Debug, Default)]
struct Health {
    failure: Option<String>,
    /// The person has closed the message about it.
    dismissed: bool,
    /// The next look at the file, after a refresh that was much work.
    not_before: Option<Instant>,
}

impl Health {
    /// Pauses after a refresh that took `spent`, so that the app is idle most of the time.
    fn rest(&mut self, now: Instant, spent: Duration) {
        let pause = (spent * 5).min(Duration::from_secs(60));
        self.not_before = (pause > POLL).then(|| now + pause);
    }

    fn may_look(&self, now: Instant) -> bool {
        self.not_before.is_none_or(|at| now >= at)
    }

    /// Returns the message to show now: a failure is shown once, not at every try.
    fn failed(&mut self, message: String) -> Option<String> {
        if self.failure.as_ref() == Some(&message) {
            return None;
        }
        self.dismissed = false;
        self.failure = Some(message.clone());
        Some(message)
    }

    /// Returns the message that no longer holds.
    fn works(&mut self) -> Option<String> {
        self.dismissed = false;
        self.failure.take()
    }

    fn standing(&self) -> Option<&String> {
        self.failure.as_ref().filter(|_| !self.dismissed)
    }
}

#[derive(Default)]
pub struct Watch {
    hands: RefCell<Hands>,
    health: RefCell<Health>,
    /// The file that was opened.
    file: Cell<Option<FileId>>,
    asked_again: Cell<bool>,
    looking: Cell<bool>,
    refreshes: Rounds,
    /// The project to show from the next refresh on, if it is another one than now.
    wanted: RefCell<Option<String>>,
}

impl Watch {
    /// The message that the error banner goes back to when nothing else is wrong.
    pub fn standing_failure(&self) -> Option<String> {
        self.health.borrow().standing().cloned()
    }

    pub fn dismiss_failure(&self) {
        self.health.borrow_mut().dismissed = true;
    }

    /// Whether a key is held down and presses itself again and again.
    pub fn key_repeats(&self) -> bool {
        self.hands.borrow().repeats
    }

    pub fn wants_no_project(&self) -> bool {
        self.wanted.borrow().is_none()
    }

    pub fn want_project(&self, id: &str) {
        self.wanted.replace(Some(id.to_string()));
    }
}

impl App {
    pub fn watch_store(self: &Rc<Self>) {
        // It sees every event before the widgets do and takes none away from them.
        let events = gtk::EventControllerLegacy::new();
        events.set_propagation_phase(gtk::PropagationPhase::Capture);
        let app = Rc::clone(self);
        let last_place = Cell::new(None);
        events.connect_event(move |_, event| {
            let mut hands = app.watch.hands.borrow_mut();
            let now = Instant::now();
            match event.event_type() {
                gdk::EventType::ButtonPress | gdk::EventType::TouchBegin => {
                    hands.pressed = Some(now);
                }
                gdk::EventType::ButtonRelease
                | gdk::EventType::TouchEnd
                | gdk::EventType::TouchCancel => hands.pressed = None,
                // GTK repeats the last motion after each layout.
                gdk::EventType::MotionNotify
                    if last_place.replace(event.position()) != event.position() =>
                {
                    hands.moved = Some(now);
                }
                gdk::EventType::KeyPress => {
                    let key = event
                        .downcast_ref::<gdk::KeyEvent>()
                        .map(|key| key.keycode());
                    hands.repeats = hands.key == key;
                    hands.key = key;
                }
                gdk::EventType::KeyRelease => (hands.key, hands.repeats) = (None, false),
                _ => (),
            }
            glib::Propagation::Proceed
        });
        self.window.add_controller(events);

        let app = Rc::clone(self);
        let timer = glib::timeout_add_local(POLL, move || {
            app.poll();
            glib::ControlFlow::Continue
        });
        let timer = Cell::new(Some(timer));
        self.window.connect_destroy(move |_| {
            if let Some(timer) = timer.take() {
                timer.remove();
            }
        });
        // Not at once: the click that brings the window to the front may still be under way.
        let app = Rc::clone(self);
        self.window.connect_is_active_notify(move |window| {
            if window.is_active() {
                app.poll_again();
            } else {
                // The release of a key that is down now goes to another window.
                let mut hands = app.watch.hands.borrow_mut();
                (hands.key, hands.repeats) = (None, false);
            }
        });
    }

    fn poll_again(self: &Rc<Self>) {
        if !self.watch.asked_again.replace(true) {
            let app = Rc::clone(self);
            glib::timeout_add_local_once(POLL_AGAIN, move || {
                app.watch.asked_again.set(false);
                app.poll();
            });
        }
    }

    /// Looks whether other programs have changed something, and shows it.
    fn poll(self: &Rc<Self>) {
        let watch = &self.watch;
        if self.usable.get() != Some(true)
            || !watch.health.borrow().may_look(Instant::now())
            || watch.looking.replace(true)
        {
            return;
        }
        let app = Rc::clone(self);
        glib::spawn_future_local(async move {
            let look =
                |bridge: &Bridge| Ok::<_, BridgeError>((bridge.data_version()?, bridge.file()));
            let found = app.core.read(look).await;
            let watch = &app.watch;
            watch.looking.set(false);
            if let Ok((version, _)) = &found
                && app.is_search_older_than(*version)
            {
                if app.hands_are_busy() {
                    app.poll_again();
                } else {
                    watch.hands.borrow_mut().waiting = None;
                    app.search_now();
                }
            }
            let shown = app.state.borrow().data_version;
            // The core's version says nothing about a file that was moved away.
            if found.is_ok_and(|(version, file)| version == shown && file == watch.file.get())
                && watch.health.borrow().failure.is_none()
                && watch.wanted.borrow().is_none()
            {
                return;
            }
            if app.hands_are_busy() {
                app.poll_again();
            } else {
                drop(app.ask_refresh(false));
            }
        });
    }

    fn hands_are_busy(&self) -> bool {
        self.has_open_popover() || self.watch.hands.borrow_mut().busy(Instant::now())
    }

    /// Whether a menu, a list of choices, a calendar or a form is open over the page. What is behind
    /// it must not move.
    fn has_open_popover(&self) -> bool {
        // The menu of a text field is GTK's own. It has the keyboard focus while it is open.
        widgets::has_open_popover()
            || GtkWindowExt::focus(&self.window)
                .and_then(|focus| focus.ancestor(gtk::Popover::static_type()))
                .is_some_and(|popover| popover.is_mapped())
    }

    /// Opens the data file and shows the board for the first time.
    pub async fn read_board(self: &Rc<Self>) {
        let waiting = self.waiting_to_open("the board");
        let opened = self.core.read(|bridge| Ok(bridge.file())).await;
        match opened {
            Ok(file) => {
                self.watch.file.set(file);
                // So that the first change does not have to wait for it.
                let app = Rc::clone(self);
                glib::spawn_future_local(async move {
                    let _ = app.core.write(|_| Ok::<_, BridgeError>(())).await;
                });
                self.fill_empty_page(true);
                self.usable.set(Some(true));
                self.refreshed().await;
            }
            Err(err) => {
                self.fill_empty_page(false);
                self.usable.set(Some(false));
                self.show_bridge_error(&err);
                self.render();
            }
        }
        drop(waiting);
    }

    /// Says in the header that something is being read, if that takes long.
    pub fn waiting_to_open(self: &Rc<Self>, what: &str) -> Waiting {
        let app = Rc::clone(self);
        Waiting::new(&format!("Opening {what}"), move |words| {
            app.opening.replace(words.to_string());
            app.show_signs();
        })
    }

    /// Reads the data and shows it, soon.
    pub fn refresh(self: &Rc<Self>) {
        drop(self.ask_refresh(true));
    }

    /// Reads the data and shows it. Afterwards the window shows at least what is stored now, unless
    /// that failed or a menu is open.
    pub async fn refreshed(self: &Rc<Self>) {
        let _ = self.ask_refresh(true).await;
    }

    /// `urgent`: the person has done something and waits for the result.
    fn ask_refresh(self: &Rc<Self>, urgent: bool) -> oneshot::Receiver<()> {
        let over = self.watch.refreshes.ask(urgent);
        if self.watch.refreshes.begin() {
            let app = Rc::clone(self);
            glib::spawn_future_local(async move {
                while let Some(round) = app.watch.refreshes.next() {
                    app.read_and_show(round.urgent).await;
                }
            });
        }
        over
    }

    async fn read_and_show(self: &Rc<Self>, urgent: bool) {
        let watch = &self.watch;
        let started = Instant::now();
        let read = loop {
            let wanted = watch.wanted.borrow().clone();
            let shown = self.state.borrow().selected_project_id.clone();
            let open = self.panel.parts().map(|parts| parts.whereabouts());
            let writes = self.core.writes();
            let waiting = wanted
                .as_ref()
                .filter(|id| shown.as_ref() != Some(id))
                .map(|_| self.waiting_to_open("the project"));
            let project = wanted.clone().or(shown);
            let read = move |bridge: &Bridge| Read::new(bridge, project.as_deref(), open);
            let read = self.core.read(read).await;
            drop(waiting);
            // It must be newer than every change that is shown already, and of the right project.
            if self.core.writes() != writes || *watch.wanted.borrow() != wanted {
                continue;
            }
            if let Ok(Some(read)) = &read
                && let Some(home) = self.project_to_go_back_to(&read.state)
            {
                watch.want_project(&home);
                continue;
            }
            break read;
        };
        let spent = started.elapsed();
        let read = match read {
            Ok(Some(read)) => read,
            // Still changing. What is shown stays, with its old version, so the next look tries again.
            Ok(None) => return,
            Err(err) => {
                watch.wanted.take();
                let message = format_bridge_error(&err);
                let news = watch.health.borrow_mut().failed(message);
                if let Some(message) = news {
                    self.set_error(message);
                }
                return self.render();
            }
        };
        let switching = watch.wanted.borrow().is_some();
        let must_wait = match urgent {
            true => !switching && self.has_open_popover(),
            false => self.hands_are_busy(),
        };
        if must_wait {
            return self.poll_again();
        }

        let begun = Instant::now();
        watch.hands.borrow_mut().waiting = None;
        let past = watch.health.borrow_mut().works();
        if let Some(past) = past {
            self.withdraw_error(&past);
        }
        let Read { state, gone } = read;
        if watch.wanted.take().is_some() {
            self.leave_task_of_another_project(&state);
        }
        self.panel.note_gone(gone);
        self.state.borrow_mut().show(state);
        self.render();
        watch.health.borrow_mut().rest(Instant::now(), spent);
        glib::g_debug!(
            "bloody-board",
            "refresh to version {}: read {spent:?}, all {:?}, window {:?}",
            self.state.borrow().data_version,
            started.elapsed(),
            begun.elapsed()
        );
    }

    /// Brings every part of the window in line with the state.
    pub fn render(self: &Rc<Self>) {
        self.render_panel();
        self.render_header();
        self.render_sidebar();
        self.render_board();
        self.update_project_key_preview();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const MS: Duration = Duration::from_millis(1);

    #[test]
    fn a_refresh_waits_for_a_click_but_not_forever() {
        let start = Instant::now();
        let mut hands = Hands::default();
        assert!(!hands.busy(start));

        hands.pressed = Some(start);
        assert!(hands.busy(start + 9000 * MS));
        assert!(!hands.busy(start + 11_000 * MS));
        hands.pressed = None;

        hands.moved = Some(start);
        assert!(hands.busy(start + 100 * MS));
        assert!(!hands.busy(start + 500 * MS));
        hands.waiting = None;

        // A pointer that never rests gets its refresh too, and then a new wait begins.
        let mut waits = Vec::new();
        for tenth in 0..70 {
            let now = start + tenth * 100 * MS;
            hands.moved = Some(now);
            if !hands.busy(now) {
                // Also not while it is being read.
                assert!(!hands.busy(now + 50 * MS));
                hands.waiting = None;
                waits.push(tenth);
            }
        }
        assert_eq!(waits, [30, 61]);
    }

    #[test]
    fn a_failure_is_shown_once_and_withdrawn_when_it_is_over() {
        let mut health = Health::default();
        assert_eq!(health.works(), None);
        assert_eq!(health.failed("Gone.".into()).as_deref(), Some("Gone."));
        assert_eq!(health.failed("Gone.".into()), None);
        assert!(health.standing().is_some());
        health.dismissed = true;
        assert_eq!(health.failed("Gone.".into()), None);
        assert!(health.standing().is_none());
        assert_eq!(health.failed("Full.".into()).as_deref(), Some("Full."));
        assert_eq!(health.works().as_deref(), Some("Full."));
        assert_eq!(health.failed("Gone.".into()).as_deref(), Some("Gone."));
    }

    #[test]
    fn a_slow_file_is_looked_at_less_often() {
        let now = Instant::now();
        let mut health = Health::default();
        health.rest(now, 150 * MS);
        assert!(health.may_look(now));
        health.rest(now, 5000 * MS);
        assert!(!health.may_look(now + 24_000 * MS));
        assert!(health.may_look(now + 25_000 * MS));
    }
}
