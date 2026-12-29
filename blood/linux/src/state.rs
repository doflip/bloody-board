use crate::bridge::{
    Bridge, BridgeError, Label, Lane, Module, Priority, Project, Task, TaskKind, TaskStatus,
};

#[derive(Debug, Default)]
pub struct BoardState {
    pub projects: Vec<Project>,
    pub selected_project_id: Option<String>,
    pub lanes: Vec<Lane>,
    pub labels: Vec<Label>,
    pub modules: Vec<Module>,
    pub tasks: Vec<Task>,
    pub selected_task_id: Option<String>,
    pub data_version: u64,
    pub error: Option<String>,
}

impl BoardState {
    pub fn refresh_from(&mut self, bridge: &Bridge) -> Result<(), BridgeError> {
        // Read first: if another program commits during the reads below, the next poll notices.
        let data_version = bridge.data_version()?;
        let projects = bridge.projects(false)?;
        let selected_project_id = match &self.selected_project_id {
            Some(id) if projects.iter().any(|p| &p.id == id) => Some(id.clone()),
            _ => projects.first().map(|p| p.id.clone()),
        };

        let (lanes, labels, modules, tasks) = match &selected_project_id {
            Some(id) => (
                bridge.lanes(id)?,
                bridge.labels(id)?,
                bridge.modules(id)?,
                bridge.tasks(id)?,
            ),
            None => Default::default(),
        };

        let selected_task_id = self
            .selected_task_id
            .as_ref()
            .filter(|id| tasks.iter().any(|t| &t.id == *id))
            .cloned();

        self.projects = projects;
        self.selected_project_id = selected_project_id;
        self.lanes = lanes;
        self.labels = labels;
        self.modules = modules;
        self.tasks = tasks;
        self.selected_task_id = selected_task_id;
        self.data_version = data_version;
        Ok(())
    }

    pub fn active_project(&self) -> Option<&Project> {
        let id = self.selected_project_id.as_deref()?;
        self.projects.iter().find(|p| p.id == id)
    }

    pub fn active_project_index(&self) -> Option<usize> {
        let id = self.selected_project_id.as_deref()?;
        self.projects.iter().position(|p| p.id == id)
    }

    pub fn selected_task(&self) -> Option<&Task> {
        let id = self.selected_task_id.as_deref()?;
        self.tasks.iter().find(|t| t.id == id)
    }

    pub fn tasks_in_lane(&self, lane_id: &str) -> Vec<&Task> {
        self.tasks
            .iter()
            .filter(|task| task.lane_id == lane_id)
            .collect()
    }

    pub fn task_count_in_lane(&self, lane_id: &str) -> usize {
        self.tasks
            .iter()
            .filter(|task| task.lane_id == lane_id)
            .count()
    }
}

pub fn display_task_id(project_key: &str, number: i64) -> String {
    format!("{project_key}-{number}")
}

pub fn format_version_stamp(
    app_version: &str,
    abi_version: u32,
    blood_build: &str,
) -> String {
    format!("bloody-board:{app_version} (abi {abi_version}) · blood:{blood_build}")
}

pub fn format_project_header(project: Option<&Project>) -> String {
    match project {
        Some(project) => format!("{} · {}", project.key, project.name),
        None => "No project selected".to_string(),
    }
}

pub fn format_bridge_error(error: &BridgeError) -> String {
    if error.kind == "invalid_input" {
        error.message.clone()
    } else {
        format!("{} ({})", error.message, error.kind)
    }
}

pub fn normalize_optional_due_date(input: &str) -> Option<String> {
    let trimmed = input.trim();
    if trimmed.is_empty() {
        None
    } else {
        Some(trimmed.to_string())
    }
}

/// A property shown on a card.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Chip {
    Priority(Priority),
    Label { name: String, color: String },
    Module(String),
    Due { date: String, state: DueState },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DueState {
    Later,
    Today,
    Overdue,
}

pub fn is_task_done(task: &Task) -> bool {
    task.status == TaskStatus::Done || task.completed_at.is_some()
}

/// The labels of a task, in the project's order.
pub fn label_chips(task: &Task, labels: &[Label]) -> Vec<Chip> {
    let used = labels
        .iter()
        .filter(|label| task.label_ids.contains(&label.id));
    used.map(|label| Chip::Label {
        name: label.name.clone(),
        color: label.color.clone(),
    })
    .collect()
}

pub fn module_chip(task: &Task, modules: &[Module]) -> Option<Chip> {
    let id = task.module_id.as_deref()?;
    let module = modules.iter().find(|module| module.id == id)?;
    Some(Chip::Module(module.name.clone()))
}

/// The chips of a card. `today` is `YYYY-MM-DD`; the task's type is an icon of its own.
pub fn card_chips(task: &Task, labels: &[Label], modules: &[Module], today: &str) -> Vec<Chip> {
    let mut chips = Vec::new();
    if !task.priority.is_default() {
        chips.push(Chip::Priority(task.priority));
    }
    chips.extend(label_chips(task, labels));
    chips.extend(module_chip(task, modules));
    if let Some(date) = task.due_date.as_deref().filter(|date| !date.is_empty()) {
        let state = if date == today {
            DueState::Today
        } else if date < today && !is_task_done(task) {
            DueState::Overdue
        } else {
            DueState::Later
        };
        chips.push(Chip::Due {
            date: date.to_string(),
            state,
        });
    }
    chips
}

/// `2026-11-17` as `Nov 17`.
pub fn short_date(date: &str) -> String {
    const MONTHS: [&str; 12] = [
        "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
    ];
    let mut parts = date.split('-').skip(1).map(str::parse::<usize>);
    match (parts.next(), parts.next()) {
        (Some(Ok(month @ 1..=12)), Some(Ok(day))) => format!("{} {day}", MONTHS[month - 1]),
        _ => date.to_string(),
    }
}

/// What a chip says to a screen reader and in its tooltip, where colour and icon don't.
pub fn chip_description(chip: &Chip) -> String {
    match chip {
        Chip::Priority(priority) => format!("Priority: {}", priority.label()),
        Chip::Label { name, .. } => format!("Label: {name}"),
        Chip::Module(name) => format!("Module: {name}"),
        Chip::Due { date, state } => match state {
            DueState::Later => format!("Due {date}"),
            DueState::Today => format!("Due today, {date}"),
            DueState::Overdue => format!("Overdue since {date}"),
        },
    }
}

/// A card's accessible name.
pub fn card_name(project_key: &str, task: &Task, chips: &[Chip]) -> String {
    let id = display_task_id(project_key, task.number);
    let mut name = format!("{id}, {}: {}", task.kind.label(), task.title);
    for chip in chips {
        name.push_str(". ");
        name.push_str(&chip_description(chip));
    }
    name
}

/// The part of the projects that the switcher in the sidebar shows.
pub mod switcher {
    use std::ops::Range;

    /// All of them up to this many.
    const FIT: usize = 6;
    /// With more, this many between two arrows.
    pub const PAGE: usize = 4;

    pub fn has_arrows(count: usize) -> bool {
        count > FIT
    }

    pub fn shown(count: usize, start: usize) -> Range<usize> {
        if !has_arrows(count) {
            return 0..count;
        }
        let start = start.min(count - PAGE);
        start..start + PAGE
    }

    /// The start that shows project `index`, moving no further than needed.
    pub fn reveal(count: usize, start: usize, index: usize) -> usize {
        let shown = shown(count, start);
        if index < shown.start {
            index
        } else if index >= shown.end {
            index + 1 - PAGE
        } else {
            shown.start
        }
    }
}

pub fn apply_task_edits(
    base: &Task,
    title: &str,
    notes: &str,
    priority: Priority,
    kind: TaskKind,
    due_date_input: &str,
) -> Task {
    let mut edited = base.clone();
    edited.title = title.to_string();
    edited.notes = notes.to_string();
    edited.priority = priority;
    edited.kind = kind;
    edited.due_date = normalize_optional_due_date(due_date_input);
    edited
}

/// What the panel's fields hold, saved or not.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Draft {
    pub title: String,
    pub lane_id: String,
    pub kind: TaskKind,
    pub priority: Priority,
    pub due: String,
    pub notes: String,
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

    /// The fields that differ from `base`, by their names in the history.
    pub fn unsaved(&self, base: &Task) -> Vec<&'static str> {
        let base = Self::of(base);
        let fields = [
            ("title", self.title != base.title),
            ("status", self.lane_id != base.lane_id),
            ("type", self.kind != base.kind),
            ("priority", self.priority != base.priority),
            ("due date", self.due != base.due),
            ("notes", self.notes != base.notes),
        ];
        let changed = fields.into_iter().filter(|(_, changed)| *changed);
        changed.map(|(name, _)| name).collect()
    }

    /// Carries unsaved edits over to `now`, the task as it is stored after another change. Returns
    /// the fields' new content and what it is to be compared with when it is saved: an edited field
    /// keeps the value it was edited from, every other field gets the stored one.
    pub fn carried_over(&self, base: &Task, now: &Task, settled: &Settled) -> (Self, Task) {
        let (mut draft, mut new_base) = (Self::of(now), now.clone());
        for field in self.unsaved(base) {
            let asked_for = match settled {
                Settled::Nothing => false,
                Settled::Field(name) => name == field,
                Settled::Everything => true,
            };
            if asked_for {
                continue;
            }
            match field {
                "title" => {
                    draft.title.clone_from(&self.title);
                    new_base.title.clone_from(&base.title);
                }
                "status" => {
                    draft.lane_id.clone_from(&self.lane_id);
                    new_base.lane_id.clone_from(&base.lane_id);
                }
                "type" => {
                    draft.kind = self.kind;
                    new_base.kind = base.kind;
                }
                "priority" => {
                    draft.priority = self.priority;
                    new_base.priority = base.priority;
                }
                "due date" => {
                    draft.due.clone_from(&self.due);
                    new_base.due_date.clone_from(&base.due_date);
                }
                _ => {
                    draft.notes.clone_from(&self.notes);
                    new_base.notes.clone_from(&base.notes);
                }
            }
        }
        (draft, new_base)
    }
}

/// Applies editable field changes first via `update_task_from`, then moves the task if the chosen
/// lane differs from `base.lane_id`. Validation errors in `update_task_from` abort before moving.
pub fn save_task_changes(
    bridge: &Bridge,
    base: &Task,
    edited: &Task,
    target_lane_id: &str,
    target_index: u32,
) -> Result<Task, BridgeError> {
    let saved = bridge.update_task_from(base, edited)?;
    if target_lane_id != base.lane_id {
        bridge.move_task(&saved.id, target_lane_id, target_index)
    } else {
        Ok(saved)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_task(
        id: &str,
        lane_id: &str,
        number: i64,
        priority: Priority,
        kind: TaskKind,
        due_date: Option<&str>,
    ) -> Task {
        Task {
            id: id.to_string(),
            project_id: "project-1".to_string(),
            lane_id: lane_id.to_string(),
            number,
            title: format!("Task {number}"),
            notes: String::new(),
            status: TaskStatus::Todo,
            priority,
            due_date: due_date.map(str::to_string),
            sort_order: number,
            created_at: 1000,
            completed_at: None,
            label_ids: Vec::new(),
            kind,
            cycle_id: None,
            module_id: None,
            commit_id: None,
            commit_date: None,
            archived_at: None,
            agent: String::new(),
            agent_session: String::new(),
        }
    }

    #[test]
    fn formatting_helpers_match_expected_labels() {
        assert_eq!(display_task_id("BB", 7), "BB-7");
        assert_eq!(
            format_version_stamp("0.1.0+abc1234", 1, "0.0.25 (store vintage #83d23375)"),
            "bloody-board:0.1.0+abc1234 (abi 1) · blood:0.0.25 (store vintage #83d23375)"
        );
        assert_eq!(format_project_header(None), "No project selected");

        let invalid = BridgeError::local("invalid_input", "Task title cannot be empty.");
        assert_eq!(format_bridge_error(&invalid), "Task title cannot be empty.");

        let not_found = BridgeError::local("not_found", "Task 't1' was not found.");
        assert_eq!(
            format_bridge_error(&not_found),
            "Task 't1' was not found. (not_found)"
        );

        assert_eq!(normalize_optional_due_date(""), None);
        assert_eq!(normalize_optional_due_date("   "), None);
        assert_eq!(
            normalize_optional_due_date(" 2026-12-31 "),
            Some("2026-12-31".to_string())
        );
    }

    #[test]
    fn board_state_groups_tasks_and_tracks_selection_across_refreshes() {
        let bridge = Bridge::open("").expect("open in-memory core");
        let mut state = BoardState::default();
        state.refresh_from(&bridge).expect("initial refresh");
        assert!(state.active_project().is_none());
        assert!(state.lanes.is_empty());
        assert!(state.tasks.is_empty());

        let project = bridge.create_project("Core UI", None).expect("project");
        state.selected_project_id = Some(project.id.clone());
        state.refresh_from(&bridge).expect("refresh after create");
        assert_eq!(
            format_project_header(state.active_project()),
            "CU · Core UI"
        );
        assert_eq!(state.lanes.len(), 4);

        let todo_lane_id = state.lanes[1].id.clone();
        let done_lane_id = state.lanes[3].id.clone();
        let t1 = bridge
            .create_task(&todo_lane_id, "First card", false)
            .expect("t1");
        let t2 = bridge
            .create_task(&todo_lane_id, "Second card", false)
            .expect("t2");
        state.selected_task_id = Some(t1.id.clone());
        state.refresh_from(&bridge).expect("refresh after tasks");

        assert_eq!(state.task_count_in_lane(&todo_lane_id), 2);
        assert_eq!(state.task_count_in_lane(&done_lane_id), 0);
        let grouped_ids: Vec<&str> = state
            .tasks_in_lane(&todo_lane_id)
            .into_iter()
            .map(|t| t.id.as_str())
            .collect();
        assert_eq!(grouped_ids, vec![t1.id.as_str(), t2.id.as_str()]);

        // Save edits + move to Done via save_task_changes.
        let base = state.selected_task().expect("selected task").clone();
        let edited = apply_task_edits(
            &base,
            "First card updated",
            "Detailed notes",
            Priority::Medium,
            TaskKind::Improvement,
            "2026-12-29",
        );
        let saved = save_task_changes(&bridge, &base, &edited, &done_lane_id, 0)
            .expect("save and move");
        assert_eq!(saved.lane_id, done_lane_id);
        assert_eq!(saved.status, TaskStatus::Done);
        assert!(saved.completed_at.is_some());

        state.refresh_from(&bridge).expect("refresh after save");
        assert_eq!(state.task_count_in_lane(&todo_lane_id), 1);
        assert_eq!(state.task_count_in_lane(&done_lane_id), 1);

        // Archiving the selected task clears selected_task_id on refresh.
        bridge.archive_task(&t1.id).expect("archive");
        state.refresh_from(&bridge).expect("refresh after archive");
        assert!(state.selected_task_id.is_none());
        assert_eq!(state.task_count_in_lane(&done_lane_id), 0);
    }

    #[test]
    fn a_restore_leaves_other_unsaved_edits_alone() {
        let bridge = Bridge::open("").expect("open in-memory core");
        let project = bridge.create_project("Drafts", None).unwrap();
        let lanes = bridge.lanes(&project.id).unwrap();
        let first = bridge.create_task(&lanes[1].id, "First", false).unwrap();
        let edited = apply_task_edits(&first, "Second", "", Priority::High, TaskKind::Bug, "");
        let base = save_task_changes(&bridge, &first, &edited, &lanes[2].id, 0).unwrap();

        let mut draft = Draft::of(&base);
        assert!(draft.unsaved(&base).is_empty());
        draft.notes = " typed ".to_string();
        draft.due = "soo".to_string();
        draft.priority = Priority::Low;
        assert_eq!(draft.unsaved(&base), ["priority", "due date", "notes"]);

        // The lane goes back; then the priority, which has an unsaved edit of its own.
        bridge.move_task(&base.id, &lanes[1].id, 0).unwrap();
        let now = bridge.tasks(&project.id).unwrap().remove(0);
        let status = Settled::Field("status".to_string());
        let (draft, base) = draft.carried_over(&base, &now, &status);
        assert_eq!(draft.lane_id, lanes[1].id);
        assert_eq!(draft.unsaved(&base), ["priority", "due date", "notes"]);
        let priority = Settled::Field("priority".to_string());
        let (mut draft, base) = draft.carried_over(&base, &now, &priority);
        assert_eq!(draft.priority, Priority::High);
        assert_eq!(draft.unsaved(&base), ["due date", "notes"]);
        assert_eq!((draft.due.as_str(), draft.notes.as_str()), ("soo", " typed "));

        // Meanwhile another program sets a value that was not edited here. Saving keeps it.
        let other = apply_task_edits(&now, "Third", "", now.priority, now.kind, "");
        bridge.update_task_from(&now, &other).unwrap();
        draft.due = "2026-12-31".to_string();
        let edited = apply_task_edits(
            &base,
            &draft.title,
            &draft.notes,
            draft.priority,
            draft.kind,
            &draft.due,
        );
        let saved = save_task_changes(&bridge, &base, &edited, &draft.lane_id, 0).unwrap();
        assert_eq!(saved.title, "Third");
        assert_eq!(saved.lane_id, lanes[1].id);
        assert_eq!(saved.priority, Priority::High);
        assert_eq!(saved.due_date.as_deref(), Some("2026-12-31"));
        assert!(saved.notes.contains("typed"));

        let everything = draft.carried_over(&base, &saved, &Settled::Everything);
        assert_eq!(everything, (Draft::of(&saved), saved));
    }

    #[test]
    fn save_task_changes_does_not_move_when_validation_fails() {
        let bridge = Bridge::open("").expect("open in-memory core");
        let project = bridge.create_project("Validation", None).unwrap();
        let lanes = bridge.lanes(&project.id).unwrap();
        let todo = &lanes[1];
        let done = &lanes[3];
        let task = bridge.create_task(&todo.id, "Check date", false).unwrap();
        let version_before = bridge.data_version().unwrap();

        let bad_edit = apply_task_edits(
            &task,
            "Check date",
            "",
            Priority::NoPriority,
            TaskKind::Task,
            "not-a-date",
        );
        let err = save_task_changes(&bridge, &task, &bad_edit, &done.id, 0).unwrap_err();
        assert_eq!(err.kind, "invalid_input");
        assert_eq!(bridge.data_version().unwrap(), version_before);

        let current = bridge.tasks(&project.id).unwrap();
        assert_eq!(current[0].lane_id, todo.id);
        assert!(current[0].completed_at.is_none());
    }

    fn sample_labels() -> Vec<Label> {
        [("l-bug", "Bug", "red"), ("l-rust", "Rust", "orange")]
            .map(|(id, name, color)| Label {
                id: id.to_string(),
                name: name.to_string(),
                color: color.to_string(),
            })
            .to_vec()
    }

    #[test]
    fn card_chips_skip_defaults_and_unknown_ids() {
        let mut plain = sample_task("t1", "l1", 1, Priority::NoPriority, TaskKind::Bug, Some(""));
        plain.label_ids = vec!["gone".to_string()];
        plain.module_id = Some("gone".to_string());
        assert_eq!(
            card_chips(&plain, &sample_labels(), &[], "2026-12-29"),
            vec![]
        );
    }

    #[test]
    fn card_chips_follow_the_projects_label_order() {
        let mut task = sample_task(
            "t2",
            "l1",
            2,
            Priority::Urgent,
            TaskKind::Bug,
            Some("2026-11-17"),
        );
        task.label_ids = vec!["l-rust".to_string(), "l-bug".to_string()];
        task.module_id = Some("m1".to_string());
        let modules = [Module {
            id: "m1".to_string(),
            name: "Board".to_string(),
        }];
        let chips = card_chips(&task, &sample_labels(), &modules, "2026-12-29");
        let label = |name: &str, color: &str| Chip::Label {
            name: name.to_string(),
            color: color.to_string(),
        };
        assert_eq!(
            chips,
            vec![
                Chip::Priority(Priority::Urgent),
                label("Bug", "red"),
                label("Rust", "orange"),
                Chip::Module("Board".to_string()),
                Chip::Due {
                    date: "2026-11-17".to_string(),
                    state: DueState::Overdue,
                },
            ]
        );
        assert_eq!(
            card_name("OB", &task, &chips),
            "OB-2, Bug: Task 2. Priority: Urgent. Label: Bug. Label: Rust. Module: Board. \
             Overdue since 2026-11-17"
        );
    }

    #[test]
    fn only_open_tasks_before_today_are_overdue() {
        let state = |due: &str, done: bool| {
            let mut task =
                sample_task("t", "l", 1, Priority::NoPriority, TaskKind::Task, Some(due));
            task.completed_at = done.then_some(1);
            match card_chips(&task, &[], &[], "2026-12-29").as_slice() {
                [Chip::Due { state, .. }] => *state,
                other => panic!("{other:?}"),
            }
        };
        assert_eq!(state("2026-12-28", false), DueState::Overdue);
        assert_eq!(state("2026-12-28", true), DueState::Later);
        assert_eq!(state("2026-12-29", false), DueState::Today);
        assert_eq!(state("2027-01-01", false), DueState::Later);
    }

    #[test]
    fn short_date_names_the_month() {
        assert_eq!(short_date("2026-11-07"), "Nov 7");
        assert_eq!(short_date("2026-13-07"), "2026-13-07");
        assert_eq!(short_date("soon"), "soon");
    }

    #[test]
    fn switcher_pages_through_many_projects() {
        assert!(!switcher::has_arrows(6));
        assert_eq!(switcher::shown(6, 3), 0..6);
        assert_eq!(switcher::shown(0, 0), 0..0);
        assert!(switcher::has_arrows(7));
        // The last page is always full: with 10 projects it starts at the seventh.
        assert_eq!(switcher::shown(10, 8), 6..10);
        assert_eq!(switcher::reveal(12, 4, 5), 4);
        assert_eq!(switcher::reveal(12, 4, 2), 2);
        assert_eq!(switcher::reveal(12, 4, 8), 5);
        assert_eq!(switcher::reveal(3, 0, 2), 0);
    }

    #[test]
    fn labels_and_modules_come_from_the_core() {
        let bridge = Bridge::open("").expect("open in-memory core");
        let project = bridge.create_project("Labels", None).expect("project");
        let call = |method: &str, args: serde_json::Value| {
            bridge
                .call_raw(method, Some(&args.to_string()))
                .expect(method)
        };
        let id = &project.id;
        call(
            "create_label",
            serde_json::json!({"project_id": id, "name": "Rust", "color": "orange"}),
        );
        call(
            "create_module",
            serde_json::json!({"project_id": id, "name": "Board", "description": ""}),
        );
        let mut state = BoardState::default();
        state.refresh_from(&bridge).expect("refresh");
        assert!(
            state
                .labels
                .iter()
                .any(|label| label.name == "Rust" && label.color == "orange")
        );
        assert_eq!(state.modules.len(), 1);
        assert_eq!(state.modules[0].name, "Board");
    }

    #[test]
    fn is_task_done_checks_status_and_completed_at() {
        let mut task = sample_task("t1", "l1", 1, Priority::NoPriority, TaskKind::Task, None);
        assert!(!is_task_done(&task));

        task.status = TaskStatus::Done;
        assert!(is_task_done(&task));

        task.status = TaskStatus::Todo;
        task.completed_at = Some(123456);
        assert!(is_task_done(&task));
    }
}
