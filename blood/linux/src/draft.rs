//! What was typed into a task but not saved, and how it goes together with changes by other
//! programs. No widgets here.

use std::borrow::Cow;

use crate::bridge::{Bridge, BridgeError, Change, Lane, Priority, Task, TaskKind};
use crate::history::{self, field_name};
use crate::state::normalize_optional_due_date;

/// The fields that can be edited in the panel.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Field {
    Title,
    Status,
    Kind,
    Priority,
    Due,
    Notes,
}

impl Field {
    pub const ALL: [Field; 6] = [
        Field::Title,
        Field::Status,
        Field::Kind,
        Field::Priority,
        Field::Due,
        Field::Notes,
    ];

    /// Its name in the history.
    pub fn name(self) -> &'static str {
        match self {
            Field::Title => "title",
            Field::Status => "status",
            Field::Kind => "type",
            Field::Priority => "priority",
            Field::Due => "due date",
            Field::Notes => "notes",
        }
    }
}

/// `Title, Status and Notes`.
pub fn list_fields(fields: &[Field]) -> String {
    let names: Vec<String> = fields.iter().map(|each| field_name(each.name())).collect();
    match names.as_slice() {
        [] => String::new(),
        [one] => one.clone(),
        [first @ .., last] => format!("{} and {last}", first.join(", ")),
    }
}

/// The values of the panel's fields, as text where they are typed as text.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Draft {
    pub title: String,
    pub lane_id: String,
    pub kind: TaskKind,
    pub priority: Priority,
    pub due: String,
    pub notes: String,
}

/// A title is one line, also when several were pasted, and is stored without spaces around it.
fn stored_title(title: &str) -> String {
    title.replace(['\n', '\r'], " ").trim().to_string()
}

impl Draft {
    pub fn of(task: &Task) -> Self {
        Self {
            title: task.title.clone(),
            lane_id: task.lane_id.clone(),
            kind: task.kind,
            priority: task.priority,
            due: task.due_date.clone().unwrap_or_default(),
            notes: task.notes.clone(),
        }
    }

    fn identical(&self, other: &Self, field: Field) -> bool {
        match field {
            Field::Title => self.title == other.title,
            Field::Status => self.lane_id == other.lane_id,
            Field::Kind => self.kind == other.kind,
            Field::Priority => self.priority == other.priority,
            Field::Due => self.due == other.due,
            Field::Notes => self.notes == other.notes,
        }
    }

    /// Whether both would be stored as the same value.
    fn same(&self, other: &Self, field: Field) -> bool {
        match field {
            Field::Title => stored_title(&self.title) == stored_title(&other.title),
            Field::Due => self.due.trim() == other.due.trim(),
            _ => self.identical(other, field),
        }
    }

    fn take(&mut self, field: Field, from: &Self) {
        match field {
            Field::Title => self.title.clone_from(&from.title),
            Field::Status => self.lane_id.clone_from(&from.lane_id),
            Field::Kind => self.kind = from.kind,
            Field::Priority => self.priority = from.priority,
            Field::Due => self.due.clone_from(&from.due),
            Field::Notes => self.notes.clone_from(&from.notes),
        }
    }

    /// `task` with these values. The lane is not among them, because it needs a move.
    fn on(&self, task: &Task) -> Task {
        Task {
            title: stored_title(&self.title),
            kind: self.kind,
            priority: self.priority,
            due_date: normalize_optional_due_date(&self.due),
            notes: self.notes.clone(),
            ..task.clone()
        }
    }

    /// The value as the panel shows it.
    pub fn shown(&self, field: Field, lanes: &[Lane]) -> String {
        let text = match field {
            Field::Title => &self.title,
            Field::Status => {
                let lane = lanes.iter().find(|lane| lane.id == self.lane_id);
                return lane.map_or("A lane that is gone", |lane| &lane.name).into();
            }
            Field::Kind => return self.kind.label().to_string(),
            Field::Priority => return self.priority.label().to_string(),
            Field::Due => &self.due,
            Field::Notes => &self.notes,
        };
        if text.trim().is_empty() {
            let word = if field == Field::Due { "None" } else { "Empty" };
            word.to_string()
        } else {
            text.clone()
        }
    }
}

/// The fields for which the stored value counts now, whatever was typed.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub enum Settled {
    #[default]
    Nothing,
    /// One field, by its name in the history.
    Field(String),
    Everything,
}

impl Settled {
    fn covers(&self, field: Field) -> bool {
        match self {
            Settled::Nothing => false,
            Settled::Field(name) => name == field.name(),
            Settled::Everything => true,
        }
    }
}

/// What a task's fields hold, and for each of them the stored value that the edit started from.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Edit {
    pub base: Draft,
    pub draft: Draft,
}

impl Edit {
    pub fn of(task: &Task) -> Self {
        Self {
            base: Draft::of(task),
            draft: Draft::of(task),
        }
    }

    fn fields(&self, which: impl Fn(Field) -> bool) -> Vec<Field> {
        Field::ALL.into_iter().filter(|each| which(*each)).collect()
    }

    /// Typed into, even if that only added a space. A refresh must leave such a field alone.
    fn touched(&self, field: Field) -> bool {
        !self.draft.identical(&self.base, field)
    }

    /// The fields that Save would write.
    pub fn unsaved(&self) -> Vec<Field> {
        self.fields(|field| !self.draft.same(&self.base, field))
    }

    /// The edited fields that another program has changed too, to another value.
    pub fn conflicts(&self, stored: &Task) -> Vec<Field> {
        let stored = Draft::of(stored);
        self.fields(|field| {
            self.touched(field)
                && !stored.same(&self.base, field)
                && !stored.same(&self.draft, field)
        })
    }

    /// Follows the task to `stored`: a field that was not typed into takes the new value, the
    /// others stay as they are.
    pub fn follow(&mut self, stored: &Task, settled: &Settled) {
        let stored = Draft::of(stored);
        for field in Field::ALL {
            if settled.covers(field) || !self.touched(field) {
                self.draft.take(field, &stored);
                self.base.take(field, &stored);
            } else if self.draft.same(&stored, field) {
                // Someone stored what was typed here.
                self.base.take(field, &stored);
            }
        }
    }

    /// Like `follow`, when `sent` was handed to the core a while ago. What was typed since then is an
    /// edit to the values that were sent, and it stays.
    pub fn follow_sent(&mut self, stored: &Task, sent: &Draft, settled: &Settled) {
        let now = Draft::of(stored);
        for field in Field::ALL {
            let typed_since = !self.draft.identical(sent, field);
            if sent.same(&now, field) {
                self.base.take(field, &now);
            }
            if settled.covers(field) && !typed_since {
                self.draft.take(field, &now);
                self.base.take(field, &now);
            }
        }
        self.follow(stored, &Settled::Nothing);
    }

    /// The same edits, made to the values in `shown`. Saving them replaces those values, but still
    /// not later ones.
    pub fn over(&self, shown: &Task) -> Self {
        Self {
            base: Draft::of(shown),
            draft: self.draft.clone(),
        }
    }

    /// Gives up the edits that are in conflict with `shown`.
    pub fn yield_to(&mut self, shown: &Task) {
        for field in self.conflicts(shown) {
            self.draft.take(field, &Draft::of(shown));
            self.base.take(field, &Draft::of(shown));
        }
    }

    /// Takes back the choice of a lane that no longer exists, and returns whether there was one.
    pub fn drop_lost_lane(&mut self, lanes: &[Lane], stored: &Task) -> bool {
        let lost = self.touched(Field::Status) && !lanes.iter().any(|l| l.id == self.draft.lane_id);
        if lost {
            self.draft.take(Field::Status, &Draft::of(stored));
            self.base.take(Field::Status, &Draft::of(stored));
        }
        lost
    }

    /// The edits as text, for the clipboard.
    pub fn to_text(&self, lanes: &[Lane]) -> String {
        let part = |field: Field| {
            let gap = if field == Field::Notes { "\n" } else { " " };
            let value = self.draft.shown(field, lanes);
            format!("{}:{gap}{value}", field_name(field.name()))
        };
        let parts: Vec<String> = self.unsaved().into_iter().map(part).collect();
        parts.join("\n")
    }
}

#[derive(Debug)]
pub enum NotSaved {
    /// Another program changed what was to be saved, or archived the task. This is the task now.
    Changed(Box<Task>),
    Failed(BridgeError),
}

impl From<BridgeError> for NotSaved {
    fn from(mut error: BridgeError) -> Self {
        match error.current.take() {
            Some(task) => Self::Changed(task),
            None => Self::Failed(error),
        }
    }
}

/// Saves the edits, unless one of the edited fields has another stored value than `edit.base` by
/// now. Then nothing is written.
///
/// The core checks the fields and writes them in one step, but it moves a task without a check. So
/// the lane is compared before anything is written and again in the answer to that write. Another
/// program's move in the moment between that answer and ours (the time of one call) is overwritten;
/// it stays in the history. A move between the two comparisons leaves the fields saved and the
/// lane in conflict.
pub fn save(bridge: &Bridge, task_id: &str, edit: &Edit) -> Result<Task, NotSaved> {
    let gone = || BridgeError::local("not_found", "This task no longer exists.");
    let now = bridge.task(task_id)?.ok_or_else(gone)?;
    if now.archived_at.is_some() || !edit.conflicts(&now).is_empty() {
        return Err(NotSaved::Changed(Box::new(now)));
    }
    let saved = bridge.update_task_checked(&edit.base.on(&now), &edit.draft.on(&now))?;
    let lane_id = &edit.draft.lane_id;
    if *lane_id == edit.base.lane_id || *lane_id == saved.lane_id {
        return Ok(saved);
    }
    if saved.lane_id != edit.base.lane_id {
        return Err(NotSaved::Changed(Box::new(saved)));
    }
    // The core takes a place after the last one as the last one.
    Ok(bridge.move_task(task_id, lane_id, u32::MAX)?)
}

/// What happened to a task that is no longer on the board.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Gone {
    Archived,
    Deleted,
    ProjectArchived(String),
    ProjectDeleted(String),
}

impl Gone {
    /// `None` if the task is on its board after all.
    pub fn find(
        bridge: &Bridge,
        task_id: &str,
        project_id: &str,
        project_name: &str,
    ) -> Result<Option<Self>, BridgeError> {
        let projects = bridge.projects(true)?;
        let name = project_name.to_string();
        match projects.iter().find(|project| project.id == project_id) {
            None => return Ok(Some(Self::ProjectDeleted(name))),
            Some(project) if project.archived => return Ok(Some(Self::ProjectArchived(name))),
            Some(_) => (),
        }
        Ok(match bridge.task(task_id)? {
            None => Some(Self::Deleted),
            Some(task) if task.archived_at.is_some() => Some(Self::Archived),
            Some(_) => None,
        })
    }

    pub fn sentence(&self) -> String {
        let what = match self {
            Self::Archived => "This task was archived.".to_string(),
            Self::Deleted => "This task was deleted.".to_string(),
            Self::ProjectArchived(name) => format!("The project “{name}” was archived."),
            Self::ProjectDeleted(name) => format!("The project “{name}” was deleted."),
        };
        format!("{what} Your edits can't be saved to it, but your text is still here.")
    }
}

/// One field of a conflict.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Clash {
    pub field: Field,
    pub theirs: String,
    pub mine: String,
    /// Who stored `theirs`, if the history has a name.
    pub by: Option<String>,
}

pub fn clashes(edit: &Edit, stored: &Task, lanes: &[Lane], changes: &[Change]) -> Vec<Clash> {
    let now = Draft::of(stored);
    let fields = edit.conflicts(stored).into_iter();
    fields
        .map(|field| Clash {
            field,
            theirs: now.shown(field, lanes),
            mine: edit.draft.shown(field, lanes),
            by: history::latest_actor(changes, field.name()),
        })
        .collect()
}

/// `refusal` is the answer to an attempt to save.
pub fn conflict_sentence(clashes: &[Clash], refusal: Option<&str>) -> String {
    let fields: Vec<Field> = clashes.iter().map(|clash| clash.field).collect();
    let what = format!(
        "This task was changed elsewhere while you were editing {}.",
        list_fields(&fields)
    );
    match refusal {
        Some(refusal) => format!("{refusal} {what}"),
        None => format!("{what} Nothing is saved until you choose."),
    }
}

pub fn keep_mine_text(unsaved: &[Field]) -> String {
    format!(
        "Save your {} over the stored value{}",
        list_fields(unsaved),
        if unsaved.len() == 1 { "" } else { "s" }
    )
}

pub fn use_theirs_text(unsaved: &[Field], conflicts: &[Field]) -> String {
    let s = if conflicts.len() == 1 { "" } else { "s" };
    let mut text = format!(
        "Replace your {} with the stored value{s}",
        list_fields(conflicts)
    );
    let others: Vec<Field> = unsaved
        .iter()
        .copied()
        .filter(|field| !conflicts.contains(field))
        .collect();
    if !others.is_empty() {
        text.push_str(&format!(
            ". Your {} stay{} as typed, not saved",
            list_fields(&others),
            if others.len() == 1 { "s" } else { "" }
        ));
    }
    text
}

/// Both texts without the beginning that they share, if that is so long that the difference could
/// be out of sight once they are shortened.
pub fn from_difference<'a>(a: &'a str, b: &'a str) -> (Cow<'a, str>, Cow<'a, str>) {
    const LONG: usize = 60;
    const BEFORE: usize = 20;
    let shared = a.chars().zip(b.chars()).take_while(|(a, b)| a == b).count();
    if shared <= LONG {
        return (a.into(), b.into());
    }
    let cut = |text: &'a str| -> Cow<'a, str> {
        let rest: String = text.chars().skip(shared - BEFORE).collect();
        format!("…{rest}").into()
    };
    (cut(a), cut(b))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::state::BoardState;
    use std::path::PathBuf;

    /// Two programs with the same file: this app and another one.
    struct Two {
        folder: PathBuf,
        app: Bridge,
        other: Bridge,
        lanes: Vec<Lane>,
        task: Task,
    }

    impl Two {
        fn new(name: &str) -> Self {
            let folder = format!("bloody-board-draft-{name}-{}", std::process::id());
            let folder = std::env::temp_dir().join(folder);
            std::fs::create_dir_all(&folder).unwrap();
            let store = folder.join("store.db");
            let app = Bridge::open(store.to_str().unwrap()).unwrap();
            let other = Bridge::open(store.to_str().unwrap()).unwrap();
            other.set_actor("codex").unwrap();
            let project = app.create_project("Two", None).unwrap();
            let lanes = app.lanes(&project.id).unwrap();
            let task = app.create_task(&lanes[1].id, "First", false).unwrap();
            Self {
                folder,
                app,
                other,
                lanes,
                task,
            }
        }

        fn stored(&self) -> Task {
            self.app.task(&self.task.id).unwrap().unwrap()
        }

        fn elsewhere(&self, change: impl Fn(&mut Task)) -> Task {
            let base = self.stored();
            let mut task = base.clone();
            change(&mut task);
            self.other.update_task_from(&base, &task).unwrap()
        }

        fn save(&self, edit: &Edit) -> Result<Task, NotSaved> {
            save(&self.app, &self.task.id, edit)
        }

        /// Asserts that nothing is written, and returns the task that came back.
        fn refused(&self, edit: &Edit) -> Task {
            let before = self.stored();
            let Err(NotSaved::Changed(now)) = self.save(edit) else {
                panic!("saved over another change");
            };
            assert_eq!(self.stored(), before);
            assert_eq!(*now, before);
            *now
        }
    }

    impl Drop for Two {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.folder);
        }
    }

    #[test]
    fn edits_to_different_fields_are_both_kept() {
        let two = Two::new("different");
        let mut edit = Edit::of(&two.task);
        edit.draft.notes = "Mine".to_string();
        edit.draft.lane_id.clone_from(&two.lanes[3].id);
        let now = two.elsewhere(|task| {
            task.title = "Theirs".to_string();
            task.priority = Priority::High;
        });
        // Before and after the window has noticed.
        let mut followed = edit.clone();
        followed.follow(&now, &Settled::Nothing);
        assert_eq!(followed.draft.title, "Theirs");
        assert_eq!(followed.unsaved(), [Field::Status, Field::Notes]);
        assert!(followed.conflicts(&now).is_empty());

        let saved = two.save(&edit).unwrap();
        assert_eq!(
            (saved.title.as_str(), saved.notes.as_str()),
            ("Theirs", "Mine")
        );
        assert_eq!(saved.priority, Priority::High);
        assert_eq!(saved.lane_id, two.lanes[3].id);
    }

    #[test]
    fn one_field_changed_twice_waits_for_a_choice() {
        let two = Two::new("same");
        let mut edit = Edit::of(&two.task);
        edit.draft.title = "Mine".to_string();
        edit.draft.notes = "My notes".to_string();
        two.elsewhere(|task| task.title = "Theirs".to_string());
        let shown = two.refused(&edit);
        edit.follow(&shown, &Settled::Nothing);
        assert_eq!(edit.draft.title, "Mine");
        assert_eq!(edit.conflicts(&shown), [Field::Title]);
        let changes = two.app.task_history(&two.task.id).unwrap();
        let clash = Clash {
            field: Field::Title,
            theirs: "Theirs".to_string(),
            mine: "Mine".to_string(),
            by: Some("codex".to_string()),
        };
        assert_eq!(clashes(&edit, &shown, &two.lanes, &changes), [clash]);

        // Saving again changes nothing about that.
        two.refused(&edit);

        // Use theirs: the other edit stays, unsaved.
        let mut theirs = edit.clone();
        theirs.yield_to(&shown);
        assert_eq!(theirs.draft.title, "Theirs");
        assert_eq!(theirs.unsaved(), [Field::Notes]);
        assert!(theirs.conflicts(&shown).is_empty());

        // Keep mine: everything is saved.
        let saved = two.save(&edit.over(&shown)).unwrap();
        assert_eq!(
            (saved.title.as_str(), saved.notes.as_str()),
            ("Mine", "My notes")
        );
    }

    #[test]
    fn keep_mine_never_replaces_a_value_that_was_not_shown() {
        let two = Two::new("third");
        let mut edit = Edit::of(&two.task);
        edit.draft.notes = "Mine".to_string();
        edit.draft.priority = Priority::Low;
        let shown = two.elsewhere(|task| task.notes = "Second".to_string());
        edit.follow(&shown, &Settled::Nothing);

        let third = two.elsewhere(|task| task.notes = "Third".to_string());
        let now = two.refused(&edit.over(&shown));
        assert_eq!(now, third);
        edit.follow(&now, &Settled::Nothing);
        assert_eq!(edit.conflicts(&now), [Field::Notes]);

        // The same with a field that was in no conflict yet.
        let now = two.elsewhere(|task| task.priority = Priority::Urgent);
        two.refused(&edit.over(&third));
        assert_eq!(edit.conflicts(&now), [Field::Priority, Field::Notes]);
        let saved = two.save(&edit.over(&now)).unwrap();
        assert_eq!(
            (saved.notes.as_str(), saved.priority),
            ("Mine", Priority::Low)
        );
    }

    #[test]
    fn a_conflict_ends_when_the_values_are_equal() {
        let two = Two::new("equal");
        let mut edit = Edit::of(&two.task);
        edit.draft.title = "  Same\n".to_string();
        edit.draft.due = " 2026-12-31".to_string();
        let now = two.elsewhere(|task| task.title = "Other".to_string());
        assert_eq!(edit.conflicts(&now), [Field::Title]);
        let now = two.elsewhere(|task| {
            task.title = "Same".to_string();
            task.due_date = Some("2026-12-31".to_string());
        });
        assert!(edit.conflicts(&now).is_empty());
        edit.follow(&now, &Settled::Nothing);
        assert!(edit.unsaved().is_empty());
        // What is being typed stays as it is.
        assert_eq!(edit.draft.title, "  Same\n");
        assert_eq!(two.save(&edit).unwrap(), now);

        // The same in the other direction: back to the value that the edit began with.
        let mut edit = Edit::of(&now);
        edit.draft.notes = "Mine".to_string();
        let changed = two.elsewhere(|task| task.notes = "Other".to_string());
        edit.follow(&changed, &Settled::Nothing);
        assert_eq!(edit.conflicts(&changed), [Field::Notes]);
        let back = two.elsewhere(|task| task.notes = String::new());
        edit.follow(&back, &Settled::Nothing);
        assert!(edit.conflicts(&back).is_empty());
        assert_eq!(edit.unsaved(), [Field::Notes]);
    }

    #[test]
    fn spaces_around_a_title_are_no_edit_but_stay_while_typing() {
        let two = Two::new("spaces");
        let mut edit = Edit::of(&two.task);
        edit.draft.title = "First ".to_string();
        assert!(edit.unsaved().is_empty());
        edit.follow(&two.task, &Settled::Nothing);
        assert_eq!(edit.draft.title, "First ");
        // A new title would change the text under the cursor, so it waits for a choice.
        let now = two.elsewhere(|task| task.title = "Other".to_string());
        edit.follow(&now, &Settled::Nothing);
        assert_eq!(edit.draft.title, "First ");
        assert_eq!(edit.conflicts(&now), [Field::Title]);
    }

    #[test]
    fn empty_text_is_an_edit_too() {
        let two = Two::new("empty");
        let start = two.elsewhere(|task| {
            task.notes = "Long".to_string();
            task.due_date = Some("2026-12-31".to_string());
        });
        let mut edit = Edit::of(&start);
        edit.draft.notes = String::new();
        edit.draft.due = " ".to_string();
        assert_eq!(edit.unsaved(), [Field::Due, Field::Notes]);
        let now = two.elsewhere(|task| task.notes = "Longer".to_string());
        assert_eq!(two.refused(&edit), now);
        let clash = &clashes(&edit, &now, &two.lanes, &[])[0];
        assert_eq!(
            (clash.theirs.as_str(), clash.mine.as_str()),
            ("Longer", "Empty")
        );
        let saved = two.save(&edit.over(&now)).unwrap();
        assert_eq!((saved.notes.as_str(), saved.due_date), ("", None));

        // And against text that was emptied elsewhere.
        let mut edit = Edit::of(&two.elsewhere(|task| task.notes = "Again".to_string()));
        edit.draft.notes = "Again and more".to_string();
        two.elsewhere(|task| task.notes = String::new());
        two.refused(&edit);

        // An empty title is refused by the core, and nothing is moved.
        let mut edit = Edit::of(&two.stored());
        edit.draft.title = " ".to_string();
        edit.draft.lane_id.clone_from(&two.lanes[2].id);
        assert!(
            matches!(two.save(&edit), Err(NotSaved::Failed(err)) if err.kind == "invalid_input")
        );
        assert_eq!(two.stored().lane_id, two.lanes[1].id);
    }

    #[test]
    fn a_task_moved_twice_waits_for_a_choice() {
        let two = Two::new("lane");
        let mut edit = Edit::of(&two.task);
        edit.draft.lane_id.clone_from(&two.lanes[3].id);
        edit.draft.title = "Mine".to_string();
        two.other
            .move_task(&two.task.id, &two.lanes[2].id, 0)
            .unwrap();
        let now = two.refused(&edit);
        assert_eq!(edit.conflicts(&now), [Field::Status]);
        let clash = &clashes(
            &edit,
            &now,
            &two.lanes,
            &two.app.task_history(&now.id).unwrap(),
        )[0];
        assert_eq!(
            (clash.theirs.as_str(), clash.mine.as_str()),
            ("In Progress", "Done")
        );
        assert_eq!(clash.by.as_deref(), Some("codex"));

        // Moved to the same lane by both: nothing to choose, and it keeps its place there.
        let mut same = edit.clone();
        same.draft.lane_id.clone_from(&two.lanes[2].id);
        assert_eq!(two.save(&same).unwrap().lane_id, two.lanes[2].id);
        let shown = two.stored();
        edit.draft.title = "Mine again".to_string();
        let saved = two.save(&edit.over(&shown)).unwrap();
        assert_eq!(saved.lane_id, two.lanes[3].id);
        assert_eq!(saved.title, "Mine again");
    }

    #[test]
    fn a_lane_that_is_gone_is_no_longer_chosen() {
        let two = Two::new("lost-lane");
        let mut edit = Edit::of(&two.task);
        edit.draft.lane_id.clone_from(&two.lanes[2].id);
        edit.draft.notes = "Mine".to_string();
        let left: Vec<Lane> = [0, 1, 3].map(|at| two.lanes[at].clone()).to_vec();
        assert!(!edit.clone().drop_lost_lane(&two.lanes, &two.task));
        assert!(edit.drop_lost_lane(&left, &two.task));
        assert_eq!(edit.unsaved(), [Field::Notes]);
    }

    #[test]
    fn nothing_is_saved_to_a_task_that_is_gone() {
        let two = Two::new("gone");
        let find = || {
            let task = &two.task;
            Gone::find(&two.app, &task.id, &task.project_id, "Two").unwrap()
        };
        let mut edit = Edit::of(&two.task);
        edit.draft.notes = "Mine".to_string();
        assert_eq!(find(), None);
        two.other.archive_task(&two.task.id).unwrap();
        assert!(two.refused(&edit).archived_at.is_some());
        assert_eq!(find(), Some(Gone::Archived));
        let args = serde_json::json!({"id": two.task.project_id, "archived": true});
        two.other
            .call_raw("set_project_archived", Some(&args.to_string()))
            .unwrap();
        assert_eq!(find(), Some(Gone::ProjectArchived("Two".to_string())));

        let missing = save(&two.app, "no-such-task", &edit);
        assert!(matches!(missing, Err(NotSaved::Failed(err)) if err.kind == "not_found"));
        let nowhere = Gone::find(&two.app, "no-such-task", "no-such-project", "Old").unwrap();
        assert_eq!(nowhere, Some(Gone::ProjectDeleted("Old".to_string())));
    }

    #[test]
    fn a_label_deleted_elsewhere_does_not_stop_a_save() {
        let two = Two::new("label");
        let call = |method: &str, args: serde_json::Value| {
            let answer = two.other.call_raw(method, Some(&args.to_string())).unwrap();
            serde_json::from_str::<serde_json::Value>(&answer).unwrap()["ok"].clone()
        };
        let project = two.task.project_id.clone();
        let label = call(
            "create_label",
            serde_json::json!({"project_id": project, "name": "Bug", "color": "red"}),
        );
        call(
            "set_task_labels",
            serde_json::json!({"task_id": two.task.id, "label_ids": [label["id"]]}),
        );
        let mut edit = Edit::of(&two.stored());
        edit.draft.notes = "Mine".to_string();
        call("delete_label", serde_json::json!({"id": label["id"]}));
        let saved = two.save(&edit).unwrap();
        assert_eq!(saved.notes, "Mine");
        assert!(saved.label_ids.is_empty());
    }

    #[test]
    fn a_restore_replaces_only_its_own_field() {
        let two = Two::new("restore");
        let mut edit = Edit::of(&two.task);
        edit.draft.notes = "Typed".to_string();
        edit.draft.priority = Priority::Low;
        let now = two.elsewhere(|task| task.priority = Priority::High);
        edit.follow(&now, &Settled::Field("priority".to_string()));
        assert_eq!(edit.draft.priority, Priority::High);
        assert_eq!(edit.unsaved(), [Field::Notes]);
        edit.follow(&now, &Settled::Everything);
        assert_eq!(edit, Edit::of(&now));
    }

    #[test]
    fn what_is_typed_while_a_save_waits_stays_and_is_no_conflict() {
        let two = Two::new("meanwhile");
        let start = Edit::of(&two.task);
        let mut sent = start.clone();
        sent.draft.title = " Mine ".to_string();
        sent.draft.notes = "First".to_string();
        let mut now = sent.clone();
        now.draft.notes = "First and more".to_string();
        now.draft.priority = Priority::High;
        let saved = two.save(&sent).unwrap();

        // The new values may be read before the answer to the save is there.
        let mut early = now.clone();
        early.follow_sent(&saved, &sent.draft, &Settled::Nothing);
        assert!(early.conflicts(&saved).is_empty());
        assert_eq!(early.unsaved(), [Field::Priority, Field::Notes]);
        assert_eq!(early.draft.title, " Mine ");

        for mut edit in [now.clone(), early] {
            edit.follow_sent(&saved, &sent.draft, &Settled::Everything);
            // As it was stored, because nobody types there.
            assert_eq!(edit.draft.title, "Mine");
            assert_eq!(edit.draft.notes, "First and more");
            assert_eq!(edit.unsaved(), [Field::Priority, Field::Notes]);
            let saved = two.save(&edit).unwrap();
            assert_eq!(saved.notes, "First and more");
            two.elsewhere(|task| task.notes = "First".to_string());
            two.elsewhere(|task| task.priority = Priority::NoPriority);
        }

        // Another program was faster in a field that was typed into after the save.
        let now_stored = two.elsewhere(|task| task.priority = Priority::Low);
        now.follow_sent(&now_stored, &sent.draft, &Settled::Everything);
        assert_eq!(now.conflicts(&now_stored), [Field::Priority]);
        assert_eq!(now.unsaved(), [Field::Priority, Field::Notes]);
    }

    #[test]
    fn a_restore_leaves_what_was_typed_after_it() {
        let two = Two::new("restore-typed");
        let sent = Edit::of(&two.task);
        let mut typed = sent.clone();
        typed.draft.title = "Typed since".to_string();
        let restored = two.elsewhere(|task| task.title = "Older".to_string());
        let title = Settled::Field("title".to_string());
        typed.follow_sent(&restored, &sent.draft, &title);
        assert_eq!(typed.draft.title, "Typed since");
        assert_eq!(typed.conflicts(&restored), [Field::Title]);

        let mut untouched = sent.clone();
        untouched.follow_sent(&restored, &sent.draft, &title);
        assert_eq!(untouched, Edit::of(&restored));
    }

    #[test]
    fn a_refresh_reads_what_another_program_wrote() {
        let two = Two::new("refresh");
        let mut state = BoardState::default();
        state.refresh_from(&two.app).unwrap();
        let version = state.data_version;
        assert_eq!(two.app.data_version().unwrap(), version);
        two.elsewhere(|task| task.title = "Theirs".to_string());
        assert_ne!(two.app.data_version().unwrap(), version);
        state.refresh_from(&two.app).unwrap();
        assert_eq!(state.tasks[0].title, "Theirs");

        // After a change of its own and one look at the data, there is nothing new to see.
        let mut edit = Edit::of(&state.tasks[0]);
        edit.draft.title = "Mine".to_string();
        edit.draft.lane_id.clone_from(&two.lanes[0].id);
        two.save(&edit).unwrap();
        state.refresh_from(&two.app).unwrap();
        assert_eq!(two.app.data_version().unwrap(), state.data_version);
    }

    #[test]
    fn a_refresh_that_fails_changes_nothing() {
        let two = Two::new("away");
        let mut state = BoardState::default();
        state.refresh_from(&two.app).unwrap();
        state.error = Some("Shown".to_string());
        let (store, away) = (two.folder.join("store.db"), two.folder.join("away.db"));
        std::fs::rename(&store, &away).unwrap();
        for _ in 0..2 {
            assert!(state.refresh_from(&two.app).is_err());
            assert_eq!(state.error.as_deref(), Some("Shown"));
            assert_eq!(state.tasks.len(), 1);
        }
        std::fs::rename(&away, &store).unwrap();
        state.refresh_from(&two.app).unwrap();
        assert_eq!(state.error.as_deref(), Some("Shown"));
    }

    #[test]
    fn the_buttons_say_what_they_do() {
        use Field::{Notes, Priority, Title};
        assert_eq!(
            keep_mine_text(&[Title, Priority, Notes]),
            "Save your Title, Priority and Notes over the stored values"
        );
        assert_eq!(
            use_theirs_text(&[Title, Notes], &[Notes]),
            "Replace your Notes with the stored value. Your Title stays as typed, not saved"
        );
        assert_eq!(
            use_theirs_text(&[Title, Notes], &[Title, Notes]),
            "Replace your Title and Notes with the stored values"
        );
    }

    #[test]
    fn long_values_are_shown_from_where_they_differ() {
        let same = "The same words at the start, ".repeat(4);
        let (a, b) = (format!("{same}then ä"), format!("{same}then ö"));
        let (theirs, mine) = from_difference(&a, &b);
        assert!(theirs.starts_with('…') && theirs.ends_with("then ä"));
        assert!(mine.ends_with("then ö") && mine.chars().count() < 30);
        assert_eq!(
            from_difference("Short", "Shirt"),
            ("Short".into(), "Shirt".into())
        );
    }
}
