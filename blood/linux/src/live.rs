//! Keeps the window in line with the data file while other programs write to it.
//!
//! There is one way to new data, `App::refresh`: after an action here at once, and otherwise from
//! `App::poll`, which looks for changes by others. It shows the new state through the same `render_*`
//! functions, and each of them changes only the widgets that show something else than before.

use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::time::{Duration, Instant};

use gtk::prelude::*;
use gtk::{gdk, glib};
use gtk4 as gtk;

use crate::bridge::{Bridge, BridgeError};
use crate::state::format_bridge_error;
use crate::ui::App;
use crate::widgets;

const POLL: Duration = Duration::from_secs(1);
/// When a refresh has to wait for the person's hands.
const POLL_AGAIN: Duration = Duration::from_millis(150);

/// What the pointer does. A refresh waits while it is on its way to a click, so that the click
/// lands on what the person saw.
#[derive(Debug, Default)]
struct Hands {
    pressed: Option<Instant>,
    moved: Option<Instant>,
    /// Since when a refresh is waiting for the pointer to rest.
    waiting: Option<Instant>,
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
        let aiming = within(self.moved, Self::REST)
            && now - *self.waiting.get_or_insert(now) < Self::PATIENCE;
        if !aiming {
            self.waiting = None;
        }
        aiming
    }
}

/// How the data file is doing.
#[derive(Debug, Default)]
struct Health {
    failure: Option<String>,
    /// The person has closed the message about it.
    dismissed: bool,
    /// The next look at the file, after one that blocked the window for long.
    not_before: Option<Instant>,
}

impl Health {
    /// Pauses after a refresh that took `spent`, so that the window is free most of the time.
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
    /// The file that was opened, by device and inode.
    file: Cell<Option<(u64, u64)>>,
    asked_again: Cell<bool>,
}

impl Watch {
    pub fn new(bridge: &Result<Bridge, BridgeError>) -> Self {
        let watch = Self::default();
        watch.file.set(bridge.as_ref().ok().and_then(Bridge::file));
        watch
    }

    /// The message that the error banner goes back to when nothing else is wrong.
    pub fn standing_failure(&self) -> Option<String> {
        self.health.borrow().standing().cloned()
    }

    pub fn dismiss_failure(&self) {
        self.health.borrow_mut().dismissed = true;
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

    /// Shows what other programs have changed since the last look, if anything.
    fn poll(self: &Rc<Self>) {
        let Ok(bridge) = &self.bridge else {
            return;
        };
        let now = Instant::now();
        let health = &self.watch.health;
        if !health.borrow().may_look(now) {
            return;
        }
        let shown = self.state.borrow().data_version;
        // The core's version says nothing about a file that was moved away.
        if bridge.data_version().is_ok_and(|version| version == shown)
            && bridge.file() == self.watch.file.get()
            && health.borrow().failure.is_none()
        {
            return;
        }
        if self.has_open_popover() || self.watch.hands.borrow_mut().busy(now) {
            self.poll_again();
            return;
        }
        self.refresh();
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

    /// Reads the data and shows it.
    pub fn refresh(self: &Rc<Self>) {
        let Some(bridge) = self.bridge_or_error() else {
            return self.render();
        };
        let started = Instant::now();
        let mut result = self.state.borrow_mut().refresh_from(bridge);
        if result.is_ok() && self.go_back_to_project() {
            result = self.state.borrow_mut().refresh_from(bridge);
        }
        let read = started.elapsed();
        match result {
            Ok(()) => {
                let past = self.watch.health.borrow_mut().works();
                if let Some(past) = past {
                    self.withdraw_error(&past);
                }
            }
            Err(err) => {
                let message = format_bridge_error(&err);
                let news = self.watch.health.borrow_mut().failed(message);
                if let Some(message) = news {
                    self.set_error(message);
                }
            }
        }
        self.render();
        let spent = started.elapsed();
        let version = self.state.borrow().data_version;
        glib::g_debug!(
            "bloody-board",
            "refresh to version {version}: read {read:?}, all {spent:?}"
        );
        self.watch.health.borrow_mut().rest(Instant::now(), spent);
    }

    fn render(self: &Rc<Self>) {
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

        // A pointer that never rests gets its refresh too, and then a new wait begins.
        let mut waits = Vec::new();
        for tenth in 0..70 {
            let now = start + tenth * 100 * MS;
            hands.moved = Some(now);
            if !hands.busy(now) {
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
