//! Small widgets that several parts of the window share. Their looks are in style.css.

use std::cell::Cell;

use gtk::prelude::*;
use gtk::{accessible, glib, pango};
use gtk4 as gtk;

use crate::bridge::Project;
use crate::icons::{self, Icon};
use crate::state::{Chip, DueState, chip_description, short_date};

pub fn hbox(spacing: i32) -> gtk::Box {
    gtk::Box::new(gtk::Orientation::Horizontal, spacing)
}

pub fn vbox(spacing: i32) -> gtk::Box {
    gtk::Box::new(gtk::Orientation::Vertical, spacing)
}

/// Takes the room that is left in a row.
pub fn spacer() -> gtk::Box {
    let spacer = hbox(0);
    spacer.set_hexpand(true);
    spacer
}

pub fn clear(container: &gtk::Box) {
    while let Some(child) = container.first_child() {
        container.remove(&child);
    }
}

pub fn children<W: IsA<gtk::Widget>>(container: &W) -> impl Iterator<Item = gtk::Widget> + use<W> {
    let first = container.first_child();
    std::iter::successors(first, |child| child.next_sibling())
}

/// Puts `child` into `list` right after `above`, or at the start. A child that is already in the
/// list keeps the keyboard focus.
pub fn place_after(list: &gtk::Box, child: &gtk::Widget, above: Option<&gtk::Widget>) {
    if child.parent().as_ref() != Some(list.upcast_ref()) {
        list.insert_child_after(child, above);
        return;
    }
    let there = match above {
        Some(above) => above.next_sibling(),
        None => list.first_child(),
    };
    if there.as_ref() != Some(child) {
        list.reorder_child_after(child, above);
    }
}

/// Holds on to what is in view of a scrolled list while rows above it come, go or change.
pub struct Anchor {
    scroll: gtk::ScrolledWindow,
    list: gtk::Box,
    /// The rows from the first visible one on, with how far they are below the upper edge.
    rows: Vec<(gtk::Widget, f64)>,
}

impl Anchor {
    /// Call it before the change. There is nothing to hold in a list that is not scrolled.
    pub fn new(scroll: &gtk::ScrolledWindow, list: &gtk::Box) -> Option<Self> {
        let top = scroll.vadjustment().value();
        if top <= 0.0 {
            return None;
        }
        let rows = children(list).filter_map(|row| {
            let bounds = row.compute_bounds(list)?;
            let visible = f64::from(bounds.y() + bounds.height()) > top;
            visible.then(|| (row, f64::from(bounds.y()) - top))
        });
        Some(Self {
            scroll: scroll.clone(),
            list: list.clone(),
            rows: rows.collect(),
        })
    }

    /// Call it after the change. The rows have no new places yet, so their heights are asked for.
    pub fn settle(self) {
        let in_list = |row: &gtk::Widget| row.parent().as_ref() == Some(self.list.upcast_ref());
        let Some((anchor, below)) = self.rows.iter().find(|(row, _)| in_list(row)) else {
            return;
        };
        let (width, mut y, mut total) = (self.list.width(), 0.0, 0.0);
        for row in children(&self.list).filter(|row| row.should_layout()) {
            if row == *anchor {
                y = total;
            }
            total += f64::from(row.measure(gtk::Orientation::Vertical, width).1);
        }
        let at = self.scroll.vadjustment();
        // The list may have become longer; the exact end is set when it gets its new size.
        at.set_upper(at.upper().max(total));
        at.set_value(y - below);
    }
}

/// One line of text that is cut with an ellipsis where it doesn't fit.
pub fn label(text: &str, class: &str) -> gtk::Label {
    let label = gtk::Label::new(Some(text));
    label.set_xalign(0.0);
    label.set_ellipsize(pango::EllipsizeMode::End);
    label.add_css_class(class);
    label
}

/// Text that wraps to the width it is given.
pub fn paragraph(text: &str, class: &str) -> gtk::Label {
    let label = gtk::Label::new(Some(text));
    label.set_xalign(0.0);
    label.set_wrap(true);
    label.set_wrap_mode(pango::WrapMode::WordChar);
    label.add_css_class(class);
    label
}

/// A line that says what the window waits for. It is only there while it says something.
pub fn sign() -> gtk::Label {
    let sign = paragraph("", "bb-sign");
    sign.set_max_width_chars(40);
    sign.set_visible(false);
    sign
}

/// Why what a form holds was refused. It is only there while there is something to say.
pub fn problem() -> gtk::Label {
    let problem = paragraph("", "bb-problem");
    problem.set_max_width_chars(34);
    problem.set_visible(false);
    problem
}

/// Text that wraps to the width of the panel and never asks for more.
pub fn wrapped(text: &str, class: &str) -> gtk::Label {
    let text = paragraph(text, class);
    text.set_max_width_chars(1);
    text.set_hexpand(true);
    text
}

/// What a list shows when it is empty.
pub fn nothing(icon: Icon, title: &str, hint: &str) -> gtk::Box {
    let empty = vbox(8);
    empty.add_css_class("bb-nothing");
    empty.append(&icons::icon(icon));
    for (text, class) in [(title, "bb-change-field"), (hint, "bb-change-source")] {
        let line = wrapped(text, class);
        line.set_xalign(0.5);
        line.set_justify(gtk::Justification::Center);
        empty.append(&line);
    }
    empty
}

/// A button with an icon and no words. `name` is its tooltip and accessible name.
pub fn icon_button(icon: Icon, name: &str) -> gtk::Button {
    let button = gtk::Button::new();
    button.set_child(Some(&icons::icon(icon)));
    button.add_css_class("bb-icon-button");
    button.set_valign(gtk::Align::Center);
    icons::name_control(&button, name);
    button
}

/// The part of a button that is painted, smaller than the part that can be clicked.
fn button_face(text: &str) -> gtk::Label {
    let face = gtk::Label::new(Some(text));
    face.add_css_class("bb-face");
    face
}

pub fn text_button(text: &str, class: &str) -> gtk::Button {
    let button = gtk::Button::new();
    button.set_child(Some(&button_face(text)));
    button.add_css_class(class);
    button.set_valign(gtk::Align::Center);
    button
}

pub fn set_button_text(button: &gtk::Button, text: &str) {
    if let Some(face) = button.child().and_downcast::<gtk::Label>() {
        face.set_text(text);
    }
}

thread_local! {
    static OPEN_POPOVERS: Cell<usize> = const { Cell::new(0) };
}

/// Whether one of the app's own popovers is open.
pub fn has_open_popover() -> bool {
    OPEN_POPOVERS.get() > 0
}

fn count_while_open(popover: &gtk::Popover) {
    popover.connect_map(|_| OPEN_POPOVERS.set(OPEN_POPOVERS.get() + 1));
    popover.connect_unmap(|_| OPEN_POPOVERS.set(OPEN_POPOVERS.get().saturating_sub(1)));
}

/// A button that opens `content` below or above it.
pub fn popover_button(
    child: &impl IsA<gtk::Widget>,
    class: &str,
    content: &impl IsA<gtk::Widget>,
) -> gtk::MenuButton {
    let popover = gtk::Popover::new();
    popover.set_has_arrow(false);
    popover.set_offset(0, 4);
    popover.set_child(Some(content));
    count_while_open(&popover);
    let button = gtk::MenuButton::new();
    button.set_child(Some(child));
    button.set_popover(Some(&popover));
    button.set_valign(gtk::Align::Center);
    button.add_css_class(class);
    button
}

pub fn primary_popover_button(text: &str, content: &impl IsA<gtk::Widget>) -> gtk::MenuButton {
    popover_button(&button_face(text), "bb-primary", content)
}

/// An item of a menu in a popover.
pub fn menu_item(icon: Option<Icon>, text: &str) -> gtk::Button {
    let item = gtk::Button::new();
    item.add_css_class("bb-menu-item");
    let row = hbox(10);
    if let Some(icon) = icon {
        row.append(&icons::icon(icon));
    }
    row.append(&label(text, "bb-option"));
    item.set_child(Some(&row));
    item
}

/// The box of a form in a popover, with its heading.
pub fn form(heading: &str) -> gtk::Box {
    let form = vbox(8);
    form.add_css_class("bb-form");
    form.append(&label(heading, "bb-section"));
    form
}

pub fn entry(placeholder: &str, name: &str) -> gtk::Entry {
    let entry = gtk::Entry::new();
    entry.set_placeholder_text(Some(placeholder));
    entry.update_property(&[accessible::Property::Label(name)]);
    entry
}

/// A list to choose one of `options` from.
pub fn select(options: &[&str], selected: usize, name: &str) -> gtk::DropDown {
    let select = gtk::DropDown::from_strings(options);
    select.set_show_arrow(false);
    select.set_factory(Some(&option_factory(true)));
    select.set_list_factory(Some(&option_factory(false)));
    select.set_selected(selected as u32);
    select.set_valign(gtk::Align::Center);
    // GTK names it after the chosen value alone.
    select.reset_relation(gtk::AccessibleRelation::LabelledBy);
    let name = name.to_string();
    let announce = move |select: &gtk::DropDown| {
        let chosen = select.selected_item().and_downcast::<gtk::StringObject>();
        let value = chosen.map(|chosen| chosen.string()).unwrap_or_default();
        select.update_property(&[accessible::Property::Label(&format!("{name}: {value}"))]);
    };
    announce(&select);
    select.connect_selected_item_notify(announce);
    if let Some(list) = select.last_child().and_downcast::<gtk::Popover>() {
        count_while_open(&list);
        // Inside another popover, GTK gives the focus to that one's button when the list closes.
        let select = select.downgrade();
        list.connect_closed(move |_| {
            let select = select.clone();
            glib::idle_add_local_once(move || {
                if let Some(select) = select.upgrade() {
                    select.grab_focus();
                }
            });
        });
    }
    select
}

fn option_factory(closed: bool) -> gtk::SignalListItemFactory {
    let factory = gtk::SignalListItemFactory::new();
    factory.connect_setup(move |_, item| {
        let Some(item) = item.downcast_ref::<gtk::ListItem>() else {
            return;
        };
        let row = hbox(8);
        let text = label("", "bb-option");
        text.set_hexpand(true);
        item.property_expression("item")
            .chain_property::<gtk::StringObject>("string")
            .bind(&text, "label", gtk::Widget::NONE);
        row.append(&text);
        if closed {
            row.append(&icons::icon(Icon::Down));
        }
        item.set_child(Some(&row));
    });
    factory
}

/// A class from style.css for a colour name the core stores.
fn color_class(name: &str) -> &'static str {
    match name {
        "indigo" => "bb-indigo",
        "blue" => "bb-blue",
        "teal" => "bb-teal",
        "green" => "bb-green",
        "yellow" => "bb-yellow",
        "orange" => "bb-orange",
        "red" => "bb-red",
        "pink" => "bb-pink",
        "purple" => "bb-purple",
        _ => "bb-gray",
    }
}

/// The project's initial beside a strip in its colour.
pub fn initial_tile(project: &Project) -> gtk::Box {
    let tile = hbox(0);
    tile.add_css_class("bb-tile");
    tile.set_halign(gtk::Align::Center);
    tile.set_valign(gtk::Align::Center);
    tile.set_hexpand(false);
    let strip = hbox(0);
    strip.add_css_class("bb-strip");
    strip.add_css_class(color_class(&project.color));
    tile.append(&strip);
    let initial: String = project.name.chars().take(1).collect();
    let initial = gtk::Label::new(Some(&initial));
    initial.set_hexpand(true);
    tile.append(&initial);
    tile
}

/// The project's own icon, or its initial if it has none.
pub fn project_mark(project: &Project, size: i32) -> gtk::Widget {
    icons::project(&project.icon, size).unwrap_or_else(|| initial_tile(project).upcast())
}

pub fn chip(chip: &Chip) -> gtk::Box {
    let widget = hbox(5);
    widget.add_css_class("bb-chip");
    let text = match chip {
        Chip::Unsaved => {
            widget.add_css_class("bb-unsaved-chip");
            widget.append(&icons::sized_icon(Icon::Compose, 12));
            Some("Not saved".to_string())
        }
        Chip::Blocked => {
            widget.add_css_class("bb-alarm");
            widget.append(&icons::sized_icon(Icon::Blocked, 12));
            Some("Blocked".to_string())
        }
        Chip::Priority(priority) => {
            widget.append(&icons::priority(*priority));
            None
        }
        Chip::Label { name, color } => {
            let dot = hbox(0);
            dot.add_css_class("bb-dot");
            dot.add_css_class(color_class(color));
            dot.set_valign(gtk::Align::Center);
            widget.append(&dot);
            Some(name.clone())
        }
        Chip::Module(name) => {
            widget.append(&icons::sized_icon(Icon::Cube, 12));
            Some(name.clone())
        }
        Chip::Due { date, state } => {
            widget.append(&icons::sized_icon(Icon::Calendar, 12));
            if *state == DueState::Overdue {
                widget.add_css_class("bb-alarm");
            }
            Some(match state {
                DueState::Today => "Today".to_string(),
                _ => short_date(date),
            })
        }
        Chip::Agent { name, blocked } => {
            widget.append(&icons::sized_icon(Icon::Spark, 12));
            let text = hbox(0);
            text.append(&label(name, "bb-chip-text"));
            if *blocked {
                widget.add_css_class("bb-agent-blocked");
                // A long name is cut, and this never is.
                text.append(&gtk::Label::new(Some(" · Blocked")));
            }
            widget.append(&text);
            None
        }
    };
    if let Some(text) = text {
        widget.append(&label(&text, "bb-chip-text"));
    }
    // The words of the others say it all.
    if !matches!(chip, Chip::Blocked | Chip::Label { .. } | Chip::Module(_)) {
        widget.set_tooltip_text(Some(&chip_description(chip)));
    }
    widget
}

/// Chips side by side, in as many rows as their width needs.
pub fn chip_row(chips: &[Chip]) -> gtk::Box {
    let row = hbox(0);
    row.set_layout_manager(Some(glib::Object::new::<ChipFlow>()));
    for each in chips {
        row.append(&chip(each));
    }
    row
}

glib::wrapper! {
    pub struct ChipFlow(ObjectSubclass<flow::ChipFlow>) @extends gtk::LayoutManager;
}

mod flow {
    use gtk::prelude::*;
    use gtk::subclass::prelude::*;
    use gtk::{Orientation, SizeRequestMode, gdk, glib};
    use gtk4 as gtk;

    const GAP: i32 = 5;

    #[derive(Default)]
    pub struct ChipFlow;

    #[glib::object_subclass]
    impl ObjectSubclass for ChipFlow {
        const NAME: &'static str = "BbChipFlow";
        type Type = super::ChipFlow;
        type ParentType = gtk::LayoutManager;
    }

    impl ObjectImpl for ChipFlow {}

    fn children(widget: &gtk::Widget) -> impl Iterator<Item = gtk::Widget> {
        crate::widgets::children(widget).filter(|child| child.should_layout())
    }

    /// Hands `place` the rectangle of each child and returns the height of all rows.
    fn arrange(
        widget: &gtk::Widget,
        width: i32,
        mut place: impl FnMut(&gtk::Widget, gdk::Rectangle),
    ) -> i32 {
        let (mut x, mut y, mut row_height) = (0, 0, 0);
        for child in children(widget) {
            // A chip wider than the whole row is cut with an ellipsis.
            let (least, wanted, ..) = child.measure(Orientation::Horizontal, -1);
            let wide = wanted.min(width).max(least);
            let (_, high, ..) = child.measure(Orientation::Vertical, wide);
            if x > 0 && x + wide > width {
                (x, y) = (0, y + row_height + GAP);
                row_height = 0;
            }
            place(&child, gdk::Rectangle::new(x, y, wide, high));
            x += wide + GAP;
            row_height = row_height.max(high);
        }
        y + row_height
    }

    impl LayoutManagerImpl for ChipFlow {
        fn request_mode(&self, _: &gtk::Widget) -> SizeRequestMode {
            SizeRequestMode::HeightForWidth
        }

        fn measure(
            &self,
            widget: &gtk::Widget,
            orientation: Orientation,
            for_size: i32,
        ) -> (i32, i32, i32, i32) {
            if orientation == Orientation::Vertical {
                let width = if for_size < 0 { i32::MAX } else { for_size };
                let height = arrange(widget, width, |_, _| ());
                return (height, height, -1, -1);
            }
            let (mut least, mut wanted) = (0, 0);
            for child in children(widget) {
                let (child_least, child_wanted, ..) = child.measure(orientation, -1);
                least = least.max(child_least);
                wanted += child_wanted + if wanted > 0 { GAP } else { 0 };
            }
            (least, wanted, -1, -1)
        }

        fn allocate(&self, widget: &gtk::Widget, width: i32, _height: i32, _baseline: i32) {
            arrange(widget, width, |child, place| {
                child.size_allocate(&place, -1)
            });
        }
    }
}
