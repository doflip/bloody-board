//! The app's icons, drawn on a 16 by 16 grid in the text colour of the widget. Colours come from
//! style.css; no icon theme or image file is involved.

use std::f64::consts::PI;

use gtk::prelude::*;
use gtk::{accessible, cairo, gsk};
use gtk4 as gtk;

use crate::bridge::{Priority, TaskKind, TaskStatus};

/// Project icons by the names the core stores, as filled paths on a 256 grid.
#[path = "../../../linux/src/icons.rs"]
#[allow(dead_code)] // Bloody Board has no icon picker.
mod symbols;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Icon {
    Alert,
    Back,
    Blocked,
    Calendar,
    Clock,
    Close,
    Commit,
    Compose,
    Cube,
    Dots,
    Down,
    Grid,
    Half,
    Layers,
    Link,
    Next,
    Plus,
    Restore,
    Search,
    Spark,
    Tag,
}

impl Icon {
    fn path(self) -> &'static str {
        match self {
            Icon::Alert => "M8 2A6 6 0 1 1 8 14A6 6 0 1 1 8 2Z M8 4.9L8 8.6 M8 10.9L8 11.1",
            Icon::Back => "M9.8 3.8L5.8 8L9.8 12.2",
            Icon::Blocked => {
                "M8 2.2A5.8 5.8 0 1 1 8 13.8A5.8 5.8 0 1 1 8 2.2Z M3.9 3.9L12.1 12.1"
            }
            Icon::Calendar => {
                "M3.4 3.4L12.6 3.4Q13.6 3.4 13.6 4.4L13.6 12.6Q13.6 13.6 12.6 13.6L3.4 13.6\
                 Q2.4 13.6 2.4 12.6L2.4 4.4Q2.4 3.4 3.4 3.4Z M2.4 6.8L13.6 6.8 M5.4 1.8L5.4 4.8 \
                 M10.6 1.8L10.6 4.8"
            }
            Icon::Clock => "M8 2A6 6 0 1 1 8 14A6 6 0 1 1 8 2Z M8 4.6L8 8L10.4 9.6",
            Icon::Close => "M3.6 3.6L12.4 12.4 M12.4 3.6L3.6 12.4",
            Icon::Commit => {
                "M8 5.4A2.6 2.6 0 1 1 8 10.6A2.6 2.6 0 1 1 8 5.4Z M1.8 8L5.4 8 M10.6 8L14.2 8"
            }
            Icon::Compose => {
                "M8.6 2.8L3.6 2.8Q2.6 2.8 2.6 3.8L2.6 12.4Q2.6 13.4 3.6 13.4L12.2 13.4\
                 Q13.2 13.4 13.2 12.4L13.2 7.6 M13.6 2.4L7 9"
            }
            Icon::Cube => {
                "M8 1.8L13.6 4.9L13.6 11.1L8 14.2L2.4 11.1L2.4 4.9Z M2.4 4.9L8 8L13.6 4.9 \
                 M8 8L8 14.2"
            }
            Icon::Dots => {
                "M3.2 6.9A1.1 1.1 0 1 1 3.2 9.1A1.1 1.1 0 1 1 3.2 6.9Z \
                 M8 6.9A1.1 1.1 0 1 1 8 9.1A1.1 1.1 0 1 1 8 6.9Z \
                 M12.8 6.9A1.1 1.1 0 1 1 12.8 9.1A1.1 1.1 0 1 1 12.8 6.9Z"
            }
            Icon::Down => "M4 6.2L8 10.2L12 6.2",
            Icon::Grid => {
                "M2.2 2.2L6.8 2.2L6.8 6.8L2.2 6.8Z M9.2 2.2L13.8 2.2L13.8 6.8L9.2 6.8Z \
                 M2.2 9.2L6.8 9.2L6.8 13.8L2.2 13.8Z M9.2 9.2L13.8 9.2L13.8 13.8L9.2 13.8Z"
            }
            Icon::Half => "M8 2A6 6 0 1 1 8 14A6 6 0 1 1 8 2Z",
            Icon::Layers => "M8 2L14 5.2L8 8.4L2 5.2Z M2 8.2L8 11.4L14 8.2 M2 11L8 14.2L14 11",
            Icon::Link => {
                "M6.8 9.2L9.2 6.8 M7.6 4.9L9.2 3.3C10.2 2.55 11.59 2.65 12.47 3.53\
                 C13.35 4.41 13.45 5.8 12.7 6.8L11.1 8.4 M8.4 11.1L6.8 12.7\
                 C5.8 13.45 4.41 13.35 3.53 12.47C2.65 11.59 2.55 10.2 3.3 9.2L4.9 7.6"
            }
            Icon::Next => "M6.2 3.8L10.2 8L6.2 12.2",
            Icon::Plus => "M8 2.6L8 13.4 M2.6 8L13.4 8",
            Icon::Restore => "M2.8 2.8L2.8 6.4L6.4 6.4 M3 6.2A5.4 5.4 0 1 1 2.8 9.8",
            Icon::Search => "M7 2.4A4.6 4.6 0 1 1 7 11.6A4.6 4.6 0 1 1 7 2.4Z M10.4 10.4L13.6 13.6",
            Icon::Spark => "M8 2L9.3 6.7L14 8L9.3 9.3L8 14L6.7 9.3L2 8L6.7 6.7Z",
            Icon::Tag => {
                "M2.2 3.2Q2.2 2.2 3.2 2.2L7.6 2.2L13.6 8.2Q14.2 8.8 13.6 9.4L9.4 13.6\
                 Q8.8 14.2 8.2 13.6L2.2 7.6Z M5.3 4.5A0.8 0.8 0 1 1 5.3 6.1A0.8 0.8 0 1 1 5.3 4.5Z"
            }
        }
    }
}

fn add_path(cr: &cairo::Context, data: &str) {
    if let Ok(path) = gsk::Path::parse(data) {
        path.to_cairo(cr);
    }
}

// A failed Cairo call leaves the icon blank, and there is nothing better to do about it.
fn stroke(cr: &cairo::Context) {
    let _ = cr.stroke();
}

fn fill(cr: &cairo::Context) {
    let _ = cr.fill();
}

fn circle(cr: &cairo::Context, radius: f64) {
    cr.new_sub_path();
    cr.arc(8.0, 8.0, radius, 0.0, 2.0 * PI);
}

/// A picture of `size` pixels, drawn on the 16 by 16 grid.
fn picture(size: i32, draw: impl Fn(&cairo::Context) + 'static) -> gtk::DrawingArea {
    let area = gtk::DrawingArea::builder()
        .content_width(size)
        .content_height(size)
        .halign(gtk::Align::Center)
        .valign(gtk::Align::Center)
        .can_target(false)
        .accessible_role(gtk::AccessibleRole::Presentation)
        .build();
    area.set_draw_func(move |area, cr, width, height| {
        let color = area.color();
        cr.scale(width as f64 / 16.0, height as f64 / 16.0);
        cr.set_line_width(1.3);
        cr.set_line_cap(cairo::LineCap::Round);
        cr.set_line_join(cairo::LineJoin::Round);
        cr.set_source_rgba(
            color.red() as f64,
            color.green() as f64,
            color.blue() as f64,
            color.alpha() as f64,
        );
        draw(cr);
    });
    area
}

pub fn icon(icon: Icon) -> gtk::DrawingArea {
    sized_icon(icon, 16)
}

pub fn sized_icon(icon: Icon, size: i32) -> gtk::DrawingArea {
    picture(size, move |cr| {
        add_path(cr, icon.path());
        match icon {
            Icon::Dots => fill(cr),
            Icon::Half => {
                stroke(cr);
                cr.arc(8.0, 8.0, 6.0, -PI / 2.0, PI / 2.0);
                fill(cr);
            }
            Icon::Down => {
                cr.set_line_width(1.8);
                stroke(cr);
            }
            _ => stroke(cr),
        }
    })
}

/// The ring that shows a lane's status.
pub fn status(status: TaskStatus) -> gtk::DrawingArea {
    let ring = picture(16, move |cr| match status {
        TaskStatus::Backlog => {
            let dash = 2.0 * PI * 6.0 / 8.0;
            cr.set_line_cap(cairo::LineCap::Butt);
            cr.set_dash(&[dash * 0.6, dash * 0.4], 0.0);
            circle(cr, 6.0);
            stroke(cr);
        }
        TaskStatus::Todo => {
            circle(cr, 6.0);
            stroke(cr);
        }
        TaskStatus::Doing => {
            circle(cr, 6.0);
            stroke(cr);
            cr.arc(8.0, 8.0, 3.8, -PI / 2.0, PI / 2.0);
            fill(cr);
        }
        TaskStatus::Done => {
            circle(cr, 6.4);
            fill(cr);
            cr.set_operator(cairo::Operator::DestOut);
            cr.set_line_width(1.5);
            add_path(cr, "M5.2 8.2L7.2 10.2L10.8 6.2");
            stroke(cr);
        }
    });
    ring.add_css_class(match status {
        TaskStatus::Backlog => "bb-status-backlog",
        TaskStatus::Todo => "bb-status-todo",
        TaskStatus::Doing => "bb-status-doing",
        TaskStatus::Done => "bb-status-done",
    });
    ring
}

/// The badge that shows a task's type.
pub fn kind(kind: TaskKind) -> gtk::DrawingArea {
    let badge = picture(16, move |cr| {
        cr.set_line_width(1.2);
        match kind {
            TaskKind::Task => add_path(
                cr,
                "M4.6 3.8L11.4 3.8Q12.2 3.8 12.2 4.6L12.2 11.4Q12.2 12.2 11.4 12.2L4.6 12.2\
                 Q3.8 12.2 3.8 11.4L3.8 4.6Q3.8 3.8 4.6 3.8Z M6 8.1L7.4 9.5L10 6.6",
            ),
            TaskKind::Bug => add_path(
                cr,
                "M5.6 7Q5.6 5.4 8 5.4Q10.4 5.4 10.4 7L10.4 10Q10.4 12.6 8 12.6Q5.6 12.6 5.6 10Z \
                 M6.2 5.2Q6.2 3.4 8 3.4Q9.8 3.4 9.8 5.2 M3.4 6.2L5.6 7 M3.2 9L5.6 9 M3.4 12L5.8 11 \
                 M12.6 6.2L10.4 7 M12.8 9L10.4 9 M12.6 12L10.2 11",
            ),
            TaskKind::Feature => {
                add_path(
                    cr,
                    "M8 2.4Q8.5 7.5 13.6 8Q8.5 8.5 8 13.6Q7.5 8.5 2.4 8Q7.5 7.5 8 2.4Z",
                );
                let _ = cr.fill_preserve();
            }
            TaskKind::Improvement => add_path(
                cr,
                "M4.6 3.8L11.4 3.8Q12.2 3.8 12.2 4.6L12.2 11.4Q12.2 12.2 11.4 12.2L4.6 12.2\
                 Q3.8 12.2 3.8 11.4L3.8 4.6Q3.8 3.8 4.6 3.8Z M6.2 9.8L9.8 6.2 \
                 M7 6.2L9.8 6.2L9.8 9",
            ),
        }
        stroke(cr);
    });
    badge.add_css_class("bb-kind");
    badge.add_css_class(match kind {
        TaskKind::Task => "bb-kind-task",
        TaskKind::Bug => "bb-kind-bug",
        TaskKind::Feature => "bb-kind-feature",
        TaskKind::Improvement => "bb-kind-improvement",
    });
    badge
}

/// Signal bars, or a filled square with an exclamation mark for urgent.
pub fn priority(priority: Priority) -> gtk::DrawingArea {
    let (lit, class) = match priority {
        Priority::NoPriority => (0, "bb-priority-low"),
        Priority::Low => (2, "bb-priority-low"),
        Priority::Medium => (3, "bb-priority-medium"),
        Priority::High => (4, "bb-priority-high"),
        Priority::Urgent => (0, "bb-priority-urgent"),
    };
    let sign = picture(12, move |cr| {
        if priority == Priority::Urgent {
            cr.set_fill_rule(cairo::FillRule::EvenOdd);
            cr.rectangle(0.0, 0.0, 16.0, 16.0);
            cr.rectangle(6.8, 3.0, 2.4, 6.0);
            cr.rectangle(6.8, 10.6, 2.4, 2.4);
            return fill(cr);
        }
        for bar in 0..4 {
            if bar == lit {
                cr.set_source_rgb(0.35, 0.35, 0.35);
            }
            let height = 4.0 + 4.0 * bar as f64;
            cr.rectangle(0.4 + 4.1 * bar as f64, 16.0 - height, 2.9, height);
            fill(cr);
        }
    });
    sign.add_css_class(class);
    sign
}

/// The brand: a drop with three lanes in it.
pub fn mark(size: i32) -> gtk::DrawingArea {
    let mark = picture(size, |cr| {
        cr.set_fill_rule(cairo::FillRule::EvenOdd);
        add_path(
            cr,
            "M8 0L12.2 5Q14.4 7.2 14.4 9.6A6.4 6.4 0 1 1 1.6 9.6Q1.6 7.2 3.8 5Z \
             M4.2 7L4.2 12.3L5.8 12.3L5.8 7Z M7.2 7L7.2 10L8.8 10L8.8 7Z \
             M10.2 7L10.2 13.3L11.8 13.3L11.8 7Z",
        );
        fill(cr);
    });
    mark.add_css_class("bb-mark");
    mark
}

/// A project's own icon: the emoji or the symbol it was given, or none.
pub fn project(name: &str, size: i32) -> Option<gtk::Widget> {
    if !name.is_ascii() {
        let emoji = gtk::Label::new(Some(name));
        emoji.set_accessible_role(gtk::AccessibleRole::Presentation);
        return Some(emoji.upcast());
    }
    // Older files leave out the `.fill` at the end of a name.
    let path = symbols::SYMBOLS.iter().find_map(|(symbol, path)| {
        (symbol.trim_end_matches(".fill") == name.trim_end_matches(".fill")).then_some(*path)
    })?;
    let symbol = picture(size, move |cr| {
        cr.scale(16.0 / 256.0, 16.0 / 256.0);
        add_path(cr, path);
        fill(cr);
    });
    Some(symbol.upcast())
}

/// Gives a control without words a tooltip and the same accessible name.
pub fn name_control(control: &(impl IsA<gtk::Widget> + IsA<gtk::Accessible>), name: &str) {
    control.set_tooltip_text(Some(name));
    control.update_property(&[accessible::Property::Label(name)]);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn paths_are_valid() {
        let icons = [
            Icon::Alert,
            Icon::Back,
            Icon::Blocked,
            Icon::Calendar,
            Icon::Clock,
            Icon::Close,
            Icon::Commit,
            Icon::Compose,
            Icon::Cube,
            Icon::Dots,
            Icon::Down,
            Icon::Grid,
            Icon::Half,
            Icon::Layers,
            Icon::Link,
            Icon::Next,
            Icon::Plus,
            Icon::Restore,
            Icon::Spark,
            Icon::Tag,
        ];
        for icon in icons {
            assert!(gsk::Path::parse(icon.path()).is_ok(), "{icon:?}");
        }
        for (name, path) in symbols::SYMBOLS {
            assert!(gsk::Path::parse(path).is_ok(), "{name}");
        }
    }
}
