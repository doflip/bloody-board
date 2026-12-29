//! The notice in the task panel: a conflict with another program, or what became of the task.

use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::time::{Duration, Instant};

use gtk::accessible;
use gtk::prelude::*;
use gtk4 as gtk;

use crate::draft::{Clash, Field, from_difference};
use crate::history::{SHORT_CHARS, SHORT_LINES, field_name, shortened};
use crate::icons::{self, Icon};
use crate::widgets::{self, hbox, label, vbox, wrapped};

/// Values that have been on the screen for a shorter time count as not seen.
const SEEN: Duration = Duration::from_millis(500);

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum View {
    Conflict {
        sentence: String,
        clashes: Vec<Clash>,
        /// What the two buttons do.
        keep: String,
        yield_to: String,
    },
    /// The task is no longer on the board.
    Gone(String),
    /// Something to know that needs no decision.
    Note(String),
    /// Why the edits were not saved when the person was elsewhere.
    NotSaved(String),
}

pub struct Notice {
    pub root: gtk::Box,
    word: gtk::Label,
    text: gtk::Label,
    scroll: gtk::ScrolledWindow,
    list: gtk::Box,
    rows: RefCell<Vec<Row>>,
    pub keep: gtk::Button,
    pub yield_to: gtk::Button,
    pub copy: gtk::Button,
    pub discard: gtk::Button,
    pub dismiss: gtk::Button,
    view: RefCell<Option<View>>,
    /// Since when the stored values are shown.
    since: Cell<Instant>,
}

struct Row {
    field: Field,
    root: gtk::Box,
    head: gtk::Label,
    theirs: Rc<Value>,
    mine: Rc<Value>,
}

/// A value, shortened if it is long, with a button for the rest.
struct Value {
    root: gtk::Box,
    text: gtk::Label,
    toggle: gtk::Button,
    name: String,
    open: Cell<bool>,
    /// The short and the whole text.
    texts: RefCell<(String, String)>,
}

impl Value {
    fn new(name: String) -> Rc<Self> {
        let text = wrapped("", "bb-clash-value");
        text.set_selectable(true);
        let toggle = widgets::text_button("Show all", "bb-secondary");
        toggle.set_halign(gtk::Align::Start);
        let root = vbox(1);
        root.append(&text);
        root.append(&toggle);
        let value = Rc::new(Self {
            root,
            text,
            toggle,
            name,
            open: Cell::new(false),
            texts: RefCell::default(),
        });
        let weak = Rc::downgrade(&value);
        value.toggle.connect_clicked(move |_| {
            if let Some(value) = weak.upgrade() {
                value.open.set(!value.open.get());
                value.update();
            }
        });
        value
    }

    fn set(&self, short: String, whole: String) {
        let texts = (short, whole);
        if *self.texts.borrow() != texts {
            self.texts.replace(texts);
            self.update();
        }
    }

    fn update(&self) {
        let texts = self.texts.borrow();
        let (short, whole) = &*texts;
        let open = self.open.get();
        self.text.set_text(if open { whole } else { short });
        self.toggle.set_visible(short != whole);
        let word = if open { "Show less" } else { "Show all" };
        widgets::set_button_text(&self.toggle, word);
        let name = format!("{word} of {}", self.name);
        self.toggle
            .update_property(&[accessible::Property::Label(&name)]);
        self.toggle
            .update_state(&[accessible::State::Expanded(Some(open))]);
    }
}

impl Row {
    fn new(field: Field) -> Self {
        let name = field_name(field.name());
        let head = label("", "bb-clash-field");
        let theirs = Value::new(format!("the stored {name}"));
        let mine = Value::new(format!("your {name}"));
        let root = vbox(4);
        root.add_css_class("bb-clash");
        root.append(&head);
        for (whose, value) in [("Theirs", &theirs), ("Mine", &mine)] {
            let line = hbox(8);
            let whose = label(whose, "bb-clash-whose");
            whose.set_valign(gtk::Align::Start);
            line.append(&whose);
            line.append(&value.root);
            root.append(&line);
        }
        Self {
            field,
            root,
            head,
            theirs,
            mine,
        }
    }

    fn set(&self, clash: &Clash) {
        let name = field_name(clash.field.name());
        self.head.set_text(&match &clash.by {
            Some(by) => format!("{name}, changed by {by}"),
            None => name,
        });
        let (theirs, mine) = from_difference(&clash.theirs, &clash.mine);
        for (value, part, whole) in [
            (&self.theirs, theirs, &clash.theirs),
            (&self.mine, mine, &clash.mine),
        ] {
            let short = shortened(&part, SHORT_CHARS, SHORT_LINES).into_owned();
            value.set(short, whole.clone());
        }
    }
}

impl Notice {
    pub fn new() -> Self {
        let root = gtk::Box::builder()
            .orientation(gtk::Orientation::Vertical)
            .spacing(6)
            .accessible_role(gtk::AccessibleRole::Group)
            .visible(false)
            .build();
        root.add_css_class("bb-notice");
        let head = hbox(8);
        let icon = icons::icon(Icon::Alert);
        icon.add_css_class("bb-notice-word");
        head.append(&icon);
        let word = label("", "bb-notice-word");
        head.append(&word);
        root.append(&head);
        let text = wrapped("", "bb-notice-text");
        root.append(&text);

        let list = vbox(8);
        let scroll = gtk::ScrolledWindow::builder()
            .hscrollbar_policy(gtk::PolicyType::Never)
            .propagate_natural_height(true)
            .max_content_height(210)
            // The bar stays visible: it is the only sign that there is more below.
            .overlay_scrolling(false)
            .child(&list)
            .build();
        root.append(&scroll);

        let button = |text: &str| widgets::text_button(text, "bb-secondary");
        let (keep, yield_to) = (button("Keep mine"), button("Use theirs"));
        let (copy, discard) = (button("Copy my text"), button("Discard my edits"));
        let dismiss = button("OK");
        copy.set_tooltip_text(Some("Copy your edits to the clipboard"));
        discard.set_tooltip_text(Some("Give up your edits and close the panel"));
        dismiss.update_property(&[accessible::Property::Label("OK, close this notice")]);
        let foot = hbox(8);
        for button in [&keep, &yield_to, &copy, &discard, &dismiss] {
            foot.append(button);
        }
        root.append(&foot);
        Self {
            root,
            word,
            text,
            scroll,
            list,
            rows: RefCell::default(),
            keep,
            yield_to,
            copy,
            discard,
            dismiss,
            view: RefCell::default(),
            since: Cell::new(Instant::now()),
        }
    }

    /// Shows `view`, or nothing. Returns what to tell a screen reader: a new notice, but not each
    /// change to one that is there.
    pub fn show(&self, view: Option<View>) -> Option<String> {
        if *self.view.borrow() == view {
            return None;
        }
        let before = self.view.replace(view);
        let view = self.view.borrow();
        self.root.set_visible(view.is_some());
        let view = view.as_ref()?;
        let conflict = matches!(view, View::Conflict { .. });
        let gone = matches!(view, View::Gone(_));
        self.scroll.set_visible(conflict);
        self.keep.set_visible(conflict);
        self.yield_to.set_visible(conflict);
        self.copy.set_visible(gone);
        self.discard.set_visible(gone);
        self.dismiss.set_visible(!conflict && !gone);

        let (word, text) = match view {
            View::Conflict {
                sentence,
                clashes,
                keep,
                yield_to,
            } => {
                let stored = |view: &View| match view {
                    View::Conflict { clashes, .. } => {
                        let values = clashes.iter().map(|each| (each.field, each.theirs.clone()));
                        values.collect()
                    }
                    _ => Vec::new(),
                };
                if before.as_ref().map(stored) != Some(stored(view)) {
                    self.since.set(Instant::now());
                }
                for (button, does) in [(&self.keep, keep), (&self.yield_to, yield_to)] {
                    button.set_tooltip_text(Some(does));
                }
                let named = |word: &str, does: &str| format!("{word}: {does}");
                self.keep
                    .update_property(&[accessible::Property::Label(&named("Keep mine", keep))]);
                self.yield_to
                    .update_property(&[accessible::Property::Label(&named(
                        "Use theirs",
                        yield_to,
                    ))]);
                self.set_clashes(clashes);
                ("Conflict", sentence.clone())
            }
            View::Gone(text) => ("No longer on the board", text.clone()),
            View::Note(text) => ("Changed elsewhere", text.clone()),
            View::NotSaved(text) => ("Not saved", text.clone()),
        };
        self.word.set_text(word);
        self.text.set_text(&text);
        self.root
            .update_property(&[accessible::Property::Label(word)]);

        let known = |view: &View| match view {
            View::Conflict { clashes, .. } => clashes.iter().map(|each| each.field).collect(),
            _ => Vec::new(),
        };
        let news = match (&before, view) {
            (Some(before @ View::Conflict { .. }), View::Conflict { .. }) => {
                known(before) != known(view)
            }
            _ => true,
        };
        news.then(|| format!("{word}. {text}"))
    }

    fn set_clashes(&self, clashes: &[Clash]) {
        let mut rows = self.rows.borrow_mut();
        rows.retain(|row| {
            let still = clashes.iter().any(|clash| clash.field == row.field);
            if !still {
                self.list.remove(&row.root);
            }
            still
        });
        for (at, clash) in clashes.iter().enumerate() {
            if rows.get(at).is_none_or(|row| row.field != clash.field) {
                let row = Row::new(clash.field);
                let above = at.checked_sub(1).map(|above| &rows[above].root);
                self.list.insert_child_after(&row.root, above);
                rows.insert(at, row);
            }
            rows[at].set(clash);
        }
    }

    /// Whether the person had time to see the stored values.
    pub fn was_seen(&self) -> bool {
        self.since.get().elapsed() >= SEEN
    }
}
