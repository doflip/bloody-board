//! What a task's history says and which of its values can be set again. No widgets here.

use std::borrow::Cow;

use crate::agent::agent_name;
use crate::bridge::{Change, Label, Lane, Module, Priority, Task, TaskStatus};
use crate::commits::commit_time;
use crate::links;
use crate::state::{short_commit, short_date};

/// The fields whose old values can be set again from the panel. Whatever else the core could
/// restore (an archived task, for one) has no button.
const RESTORABLE: [&str; 9] = [
    "title",
    "notes",
    "type",
    "priority",
    "due date",
    "commit ID",
    "module",
    "labels",
    "status",
];

/// A value longer than this is shortened in the list.
pub const SHORT_CHARS: usize = 130;
pub const SHORT_LINES: usize = 3;
/// The name of who did it can come from any program.
const ACTOR_CHARS: usize = 60;

pub fn field_name(field: &str) -> String {
    if field == "commit ID" {
        return "Commit".to_string();
    }
    let mut letters = field.trim().chars();
    match letters.next() {
        Some(first) => first.to_uppercase().chain(letters).collect(),
        None => "Change".to_string(),
    }
}

/// The first line of an entry: the field, or a sentence for what happened to the whole task.
pub fn headline(change: &Change) -> String {
    match change.field.as_str() {
        "created" if change.new_value.is_empty() => "Created".to_string(),
        "created" => format!("Created in {}", change.new_value),
        "archived" => "Archived".to_string(),
        "restored" => "Brought back from the archive".to_string(),
        field => field_name(field),
    }
}

fn shown_value<'a>(field: &str, value: &'a str) -> Cow<'a, str> {
    match field {
        _ if value.trim().is_empty() => "None".into(),
        "priority" if value == "No priority" => "None".into(),
        "due date" => {
            let short = short_date(value);
            match value.split_once('-') {
                Some((year, _)) if short != value => format!("{short}, {year}").into(),
                _ => value.into(),
            }
        }
        // Evidence and the names of agents can come from any program.
        "links" | "agent" => links::shown(value, usize::MAX).into(),
        "commit ID" => short_commit(value).into(),
        "commit date" => commit_time(value).into(),
        _ => value.into(),
    }
}

pub fn shortened(text: &str, chars: usize, lines: usize) -> Cow<'_, str> {
    let end_of_lines = text.match_indices('\n').nth(lines - 1).map(|(at, _)| at);
    let end_of_chars = text.char_indices().nth(chars).map(|(at, _)| at);
    match end_of_lines.into_iter().chain(end_of_chars).min() {
        Some(end) => format!("{}…", text[..end].trim_end()).into(),
        None => text.into(),
    }
}

/// `old → new`, or nothing for an entry that is a sentence.
pub fn values(change: &Change, whole: bool) -> Option<String> {
    let nothing = change.old_value.is_empty() && change.new_value.is_empty();
    if nothing || matches!(change.field.as_str(), "created" | "archived" | "restored") {
        return None;
    }
    let part = |value: &str| {
        let value = shown_value(&change.field, value);
        if whole {
            value.into_owned()
        } else {
            shortened(&value, SHORT_CHARS, SHORT_LINES).into_owned()
        }
    };
    // A link is made or removed, and never changed.
    if change.field == "links" && change.old_value.is_empty() {
        return Some(format!("{} added", field_name(&part(&change.new_value))));
    }
    if change.field == "links" && change.new_value.is_empty() {
        return Some(format!("{} removed", field_name(&part(&change.old_value))));
    }
    Some(format!(
        "{} → {}",
        part(&change.old_value),
        part(&change.new_value)
    ))
}

/// Who did it and, for a change from elsewhere, what became of it.
pub fn source(change: &Change) -> String {
    let outcome = match change.outcome.as_str() {
        "applied" => "synced",
        "older" => "not applied (a newer edit won)",
        other => other,
    };
    let actor = links::shown(change.actor.trim(), ACTOR_CHARS);
    let parts = [actor.as_str(), outcome];
    let parts: Vec<&str> = parts.into_iter().filter(|part| !part.is_empty()).collect();
    parts.join(" · ")
}

fn was_applied(change: &Change) -> bool {
    !matches!(change.outcome.as_str(), "older" | "refused")
}

/// Who set the value that `field` has now, if the entry has a name.
pub fn latest_actor(changes: &[Change], field: &str) -> Option<String> {
    let mut set = changes
        .iter()
        .filter(|change| was_applied(change) && change.field == field);
    let actor = set.next()?.actor.trim();
    (!actor.is_empty()).then(|| links::shown(actor, ACTOR_CHARS))
}

/// The stored task and the names that its history speaks of.
#[derive(Clone, Copy)]
pub struct Now<'a> {
    pub task: &'a Task,
    pub lanes: &'a [Lane],
    pub labels: &'a [Label],
    pub modules: &'a [Module],
}

impl Now<'_> {
    /// The task's value of `field`, written the way the history writes it.
    fn value(&self, field: &str) -> String {
        let task = self.task;
        match field {
            "title" => task.title.clone(),
            "notes" => task.notes.clone(),
            "type" => task.kind.label().to_string(),
            "priority" if task.priority == Priority::NoPriority => "No priority".to_string(),
            "priority" => task.priority.label().to_string(),
            "due date" => task.due_date.clone().unwrap_or_default(),
            "commit ID" => task.commit_id.clone().unwrap_or_default(),
            "module" => {
                let mut modules = self.modules.iter();
                let module = modules.find(|module| Some(&module.id) == task.module_id.as_ref());
                module.map(|module| module.name.clone()).unwrap_or_default()
            }
            "status" => {
                let lane = self.lanes.iter().find(|lane| lane.id == task.lane_id);
                lane.map(|lane| lane.name.clone()).unwrap_or_default()
            }
            "labels" => {
                let labels = self.labels.iter();
                let mut names: Vec<&str> = labels
                    .filter(|label| task.label_ids.contains(&label.id))
                    .map(|label| label.name.as_str())
                    .collect();
                names.sort();
                names.join(", ")
            }
            _ => String::new(),
        }
    }

    /// For the announcement after a restore.
    pub fn sentence(&self, field: &str) -> String {
        let value = self.value(field);
        let value = shown_value(field, &value);
        format!("{} is now {}", field_name(field), brief(&value))
    }

    /// The part of a list of label names that still exists, and whether that is all of it.
    fn labels_left(&self, list: &str) -> (String, bool) {
        let (mut rest, mut left, mut all) = (list, Vec::new(), true);
        while !rest.is_empty() {
            // The longest match, because a name can have a comma in it.
            let names = self.labels.iter().map(|label| label.name.as_str());
            let found = names
                .filter(|name| {
                    let after = rest.strip_prefix(name);
                    after.is_some_and(|after| after.is_empty() || after.starts_with(", "))
                })
                .max_by_key(|name| name.len());
            let end = match found {
                Some(name) => {
                    left.push(name);
                    name.len()
                }
                None => {
                    all = false;
                    rest.find(", ").unwrap_or(rest.len())
                }
            };
            rest = rest[end..].strip_prefix(", ").unwrap_or_default();
        }
        (left.join(", "), all)
    }

    /// Whether the names in `value` are names that exist.
    fn knows(&self, field: &str, value: &str) -> bool {
        match field {
            "status" => self.lanes.iter().any(|lane| lane.name == value),
            "module" => value.is_empty() || self.modules.iter().any(|each| each.name == value),
            "labels" => self.labels_left(value).1,
            _ => true,
        }
    }
}

/// For each entry, whether the value it replaced can be set again and that would change something.
///
/// The core restores lanes, labels and modules by id, but an entry only has their names of that
/// time. Where a name is gone, the latest entry tells what the task has now.
pub fn offers(changes: &[Change], now: Now) -> Vec<bool> {
    let latest = |field: &str| {
        let mut set = changes.iter().filter(|change| {
            was_applied(change)
                && (change.field == field || (field == "status" && change.field == "created"))
        });
        set.next().map(|change| change.new_value.as_str())
    };
    let known = RESTORABLE.map(|field| (field, now.value(field), latest(field)));
    let offer = |change: &Change| {
        if change.item != "task" || change.item_id != now.task.id || !change.undoable {
            return false;
        }
        let (field, wanted) = (change.field.as_str(), change.old_value.as_str());
        let Some((_, current, latest)) = known.iter().find(|(name, ..)| *name == field) else {
            return false;
        };
        if wanted == current {
            return false;
        }
        if field == "labels" && !wanted.is_empty() {
            // With none of them left, this would only take the present labels away.
            let left = now.labels_left(wanted).0;
            if left.is_empty() || left == *current {
                return false;
            }
        }
        now.knows(field, wanted) || *latest != Some(wanted)
    };
    changes.iter().map(offer).collect()
}

fn brief(value: &str) -> String {
    shortened(value, 60, 1).into_owned()
}

/// What the button of an entry does: it goes back to before that change. `unsaved` are the fields with an edit that isn't saved.
pub fn restore_text(change: &Change, now: Now, unsaved: &[&str]) -> String {
    let field = change.field.as_str();
    let name = field_name(field);
    let value = brief(&shown_value(field, &change.old_value));
    let mut text = format!("Set {name} back to {value}");
    if !now.knows(field, &change.old_value) {
        text.push_str(match field {
            "labels" => " (labels that no longer exist are left out)",
            _ => " (it has another name now)",
        });
    }
    let lane = now.lanes.iter().find(|lane| lane.name == change.old_value);
    if field == "status"
        && now.task.agent_session.holds()
        && lane.is_some_and(|lane| lane.status == TaskStatus::Done)
    {
        text.push_str(&format!(
            " (this ends the claim of {})",
            agent_name(now.task)
        ));
    }
    if unsaved.contains(&field) {
        text.push_str(&format!(" (this replaces your unsaved {name})"));
    }
    text
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::bridge::{AgentSession, Bridge};
    use crate::state::BoardState;

    fn change(field: &str, old: &str, new: &str) -> Change {
        Change {
            change: "t1".to_string(),
            item: "task".to_string(),
            item_id: "t".to_string(),
            at: 0,
            field: field.to_string(),
            old_value: old.to_string(),
            new_value: new.to_string(),
            actor: String::new(),
            outcome: String::new(),
            reason: String::new(),
            restorable: true,
            undoable: true,
        }
    }

    /// A state with one open task and these labels and modules, all of them on the task.
    fn state() -> (Bridge, BoardState) {
        let bridge = Bridge::open("").unwrap();
        let project = bridge.create_project("History", None).unwrap();
        let lanes = bridge.lanes(&project.id).unwrap();
        let task = bridge.create_task(&lanes[1].id, "Ship", false).unwrap();
        for name in ["Bug", "Rust", "Red, hot"] {
            let args = serde_json::json!({"project_id": project.id, "name": name, "color": "red"});
            bridge
                .call_raw("create_label", Some(&args.to_string()))
                .unwrap();
        }
        let mut state = BoardState {
            selected_project_id: Some(project.id),
            selected_task_id: Some(task.id),
            ..Default::default()
        };
        state.refresh_from(&bridge).unwrap();
        (bridge, state)
    }

    fn now(state: &BoardState) -> Now<'_> {
        Now {
            task: state.selected_task().unwrap(),
            lanes: &state.lanes,
            labels: &state.labels,
            modules: &state.modules,
        }
    }

    #[test]
    fn entries_read_as_in_the_design() {
        let due = change("due date", "2026-11-21", "2026-11-17");
        assert_eq!(headline(&due), "Due date");
        assert_eq!(values(&due, false).unwrap(), "Nov 21, 2026 → Nov 17, 2026");
        let priority = change("priority", "No priority", "High");
        assert_eq!(values(&priority, false).unwrap(), "None → High");
        let commit = change("commit ID", "", "43a191b0c0ffee");
        assert_eq!(headline(&commit), "Commit");
        assert_eq!(values(&commit, false).unwrap(), "None → 43a191b");

        let agent = change("agent", "codex · Working", "codex · Idle");
        assert_eq!(headline(&agent), "Agent");
        assert_eq!(
            values(&agent, false).unwrap(),
            "codex · Working → codex · Idle"
        );
        let first = change("agent", "", "x\u{202e}y · Working");
        assert_eq!(
            values(&first, false).unwrap(),
            "None → x\\u{202e}y · Working"
        );
        let added = change("links", "", "blocks OB-15");
        assert_eq!(headline(&added), "Links");
        assert_eq!(values(&added, false).unwrap(), "Blocks OB-15 added");
        let removed = change("links", "evidence https://example.org", "");
        let text = values(&removed, false).unwrap();
        assert_eq!(text, "Evidence https://example.org removed");

        for (field, new, text) in [
            ("created", "Backlog", "Created in Backlog"),
            ("archived", "", "Archived"),
            ("restored", "", "Brought back from the archive"),
        ] {
            assert_eq!(headline(&change(field, "", new)), text);
            assert_eq!(values(&change(field, "", new), false), None);
        }
    }

    #[test]
    fn unknown_fields_and_dates_do_no_harm() {
        assert_eq!(headline(&change("ärger", "", "")), "Ärger");
        assert_eq!(headline(&change("", "", "")), "Change");
        assert_eq!(values(&change("ärger", "", ""), false), None);
        let odd = change("due date", "soon", "2026-99-99");
        assert_eq!(values(&odd, false).unwrap(), "soon → 2026-99-99");
        assert_eq!(values(&change("x", "a", ""), false).unwrap(), "a → None");
    }

    #[test]
    fn long_values_are_shortened_and_still_there() {
        let long = "ü".repeat(500);
        let notes = change("notes", "a\nb\nc\nd", &long);
        let short = values(&notes, false).unwrap();
        assert_eq!(short, format!("a\nb\nc… → {}…", "ü".repeat(SHORT_CHARS)));
        assert_eq!(
            values(&notes, true).unwrap(),
            format!("a\nb\nc\nd → {long}")
        );
        assert_eq!(shortened("a\nb\nc", 130, 3), "a\nb\nc");
    }

    #[test]
    fn source_names_actor_and_outcome() {
        let source = |actor: &str, outcome: &str| {
            source(&Change {
                actor: actor.to_string(),
                outcome: outcome.to_string(),
                ..change("title", "a", "b")
            })
        };
        assert_eq!(source(" ", ""), "");
        assert_eq!(source("cli", ""), "cli");
        assert_eq!(source("", "refused"), "refused");
        assert_eq!(source("MCP", "applied"), "MCP · synced");
        assert_eq!(source("a", "older"), "a · not applied (a newer edit won)");
    }

    #[test]
    fn only_known_fields_of_this_task_with_another_value_are_offered() {
        let (_bridge, state) = state();
        let now = now(&state);
        let own = |field: &str, old: &str| Change {
            item_id: now.task.id.clone(),
            ..change(field, old, "Else")
        };
        let offered = |change: Change| offers(&[change], now)[0];
        for (field, value) in [
            ("title", "Other"),
            ("notes", "Text"),
            ("type", "Bug"),
            ("priority", "High"),
            ("due date", "2026-11-17"),
            ("commit ID", "43a191b"),
            ("labels", "Bug"),
            ("status", "Done"),
        ] {
            assert!(offered(own(field, value)), "{field}");
        }
        for (field, value) in [
            ("title", "Ship"),
            ("notes", ""),
            ("type", "Task"),
            ("priority", "No priority"),
            ("due date", ""),
            ("module", ""),
            ("labels", ""),
            ("status", "To Do"),
            ("created", "Done"),
            ("archived", ""),
            ("restored", ""),
            ("agent", "codex"),
            ("claim", "key"),
            ("commit ID", ""),
            ("commit date", "2026-12-06T10:00:00+02:00"),
        ] {
            assert!(!offered(own(field, value)), "{field}");
        }
        let title = own("title", "Other");
        for change in [
            Change {
                undoable: false,
                ..title.clone()
            },
            Change {
                item: "lane".to_string(),
                ..title.clone()
            },
            Change {
                item_id: "another".to_string(),
                ..title
            },
        ] {
            assert!(!offered(change));
        }
    }

    #[test]
    fn the_only_change_of_a_field_can_be_taken_back() {
        let (bridge, mut state) = state();
        let task = state.selected_task().unwrap().clone();
        let urgent = Task {
            priority: Priority::Urgent,
            ..task.clone()
        };
        bridge.update_task_from(&task, &urgent).unwrap();
        state.refresh_from(&bridge).unwrap();
        let changes = bridge.task_history(&task.id).unwrap();
        assert_eq!(offers(&changes, now(&state)), [true, false]);
        assert_eq!(
            restore_text(&changes[0], now(&state), &[]),
            "Set Priority back to None"
        );
        bridge.undo_change(&changes[0].change).unwrap();
        state.refresh_from(&bridge).unwrap();
        let task = state.selected_task().unwrap();
        assert_eq!(task.priority, Priority::NoPriority);
        // The way forward again is the new entry's, not the old one's.
        let changes = bridge.task_history(&task.id).unwrap();
        assert_eq!(offers(&changes, now(&state)), [true, false, false]);
    }

    #[test]
    fn names_that_are_gone() {
        let (_bridge, mut state) = state();
        let id = state.tasks[0].id.clone();
        let own = |field: &str, old: &str| Change {
            item_id: id.clone(),
            ..change(field, old, "Else")
        };
        let moved = |from: &str, to: &str| Change {
            item_id: id.clone(),
            ..change("status", from, to)
        };
        // The task left "To Do" and came back, and then the lane got another name.
        state.lanes[1].name = "Next".to_string();
        let entries = [
            moved("Done", "To Do"),
            moved("To Do", "Done"),
            own("created", ""),
        ];
        assert_eq!(offers(&entries, now(&state)), [true, false, false]);
        // It left and stayed away.
        let entries = [moved("To Do", "Done"), own("created", "")];
        state.tasks[0].lane_id = state.lanes[3].id.clone();
        assert_eq!(offers(&entries, now(&state)), [true, false]);
        assert_eq!(
            restore_text(&entries[0], now(&state), &[]),
            "Set Status back to To Do (it has another name now)"
        );

        let newest = own("labels", "Rust");
        let labels = |value: &str| offers(&[newest.clone(), own("labels", value)], now(&state))[1];
        assert!(labels("Bug, Gone"));
        assert!(labels("Red, hot"));
        assert!(!labels("Gone"));
        assert_eq!(
            restore_text(&own("labels", "Bug, Gone"), now(&state), &[]),
            "Set Labels back to Bug, Gone (labels that no longer exist are left out)"
        );
        assert_eq!(
            now(&state).labels_left("Bug, Red, hot, Rust"),
            ("Bug, Red, hot, Rust".to_string(), true)
        );
        state.tasks[0].label_ids = vec![state.labels[0].id.clone()];
        let bug = state.labels[0].name.clone();
        assert!(!offers(&[own("labels", &format!("{bug}, Gone"))], now(&state))[0]);
    }

    #[test]
    fn the_button_says_what_it_does() {
        let (_bridge, state) = state();
        let now = now(&state);
        let due = change("due date", "2026-11-17", "");
        assert_eq!(
            restore_text(&due, now, &["title"]),
            "Set Due date back to Nov 17, 2026"
        );
        assert_eq!(
            restore_text(&due, now, &["due date"]),
            "Set Due date back to Nov 17, 2026 (this replaces your unsaved Due date)"
        );
        let done = change("status", "Done", "To Do");
        assert_eq!(restore_text(&done, now, &[]), "Set Status back to Done");
        let held = Task {
            agent: "codex".to_string(),
            agent_session: AgentSession::Blocked,
            ..now.task.clone()
        };
        let held = Now { task: &held, ..now };
        assert_eq!(
            restore_text(&done, held, &[]),
            "Set Status back to Done (this ends the claim of codex)"
        );
        let backlog = change("status", "Backlog", "To Do");
        assert_eq!(
            restore_text(&backlog, held, &[]),
            "Set Status back to Backlog"
        );
        let notes = change("notes", "one\ntwo", "three");
        assert_eq!(restore_text(&notes, now, &[]), "Set Notes back to one…");
        assert_eq!(
            restore_text(&change("module", "", "Board"), now, &[]),
            "Set Module back to None"
        );
        assert_eq!(now.sentence("status"), "Status is now To Do");
    }
}
