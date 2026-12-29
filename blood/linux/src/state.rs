use std::collections::HashSet;

use crate::agent::agent_name;
use crate::bridge::{
    AgentSession, Bridge, BridgeError, Label, Lane, Module, Priority, Project, Task, TaskKind,
    TaskStatus,
};

#[derive(Debug, Default)]
pub struct BoardState {
    pub projects: Vec<Project>,
    pub selected_project_id: Option<String>,
    pub lanes: Vec<Lane>,
    pub labels: Vec<Label>,
    pub modules: Vec<Module>,
    pub tasks: Vec<Task>,
    /// The ids of the tasks that an unfinished one blocks.
    pub blocked: HashSet<String>,
    /// The project's Git repository on this computer. Empty without one.
    pub repository: String,
    pub selected_task_id: Option<String>,
    pub data_version: u64,
    pub error: Option<String>,
}

impl BoardState {
    /// Reads a project's board, or the first project's if there is none with this id. Returns `None`
    /// if other programs kept changing the data meanwhile.
    pub fn read(bridge: &Bridge, project_id: Option<&str>) -> Result<Option<Self>, BridgeError> {
        // Every call reads for itself. When another program commits in between, the parts may not
        // fit together, and then they are read again.
        for _ in 0..3 {
            // Read first: if another program commits during the reads below, the next poll notices.
            let version = bridge.data_version()?;
            let read = Self::read_once(bridge, project_id, version);
            let whole = match &read {
                Ok(read) => read.is_coherent(),
                Err(_) => false,
            };
            if whole || bridge.data_version()? == version {
                return read.map(Some);
            }
        }
        Ok(None)
    }

    /// Shows `read` from now on. The open task stays open if it is there.
    pub fn show(&mut self, read: Self) {
        let open = self.selected_task_id.take();
        *self = Self {
            selected_task_id: open.filter(|id| read.tasks.iter().any(|task| task.id == *id)),
            error: self.error.take(),
            ..read
        };
    }

    #[cfg(test)]
    pub fn refresh_from(&mut self, bridge: &Bridge) -> Result<(), BridgeError> {
        if let Some(read) = Self::read(bridge, self.selected_project_id.as_deref())? {
            self.show(read);
        }
        Ok(())
    }

    fn read_once(
        bridge: &Bridge,
        project_id: Option<&str>,
        data_version: u64,
    ) -> Result<Self, BridgeError> {
        let projects = bridge.projects(false)?;
        let wanted = projects.iter().find(|p| Some(p.id.as_str()) == project_id);
        let selected_project_id = wanted.or(projects.first()).map(|p| p.id.clone());

        let (lanes, labels, modules, tasks, blocked, repository) = match &selected_project_id {
            Some(id) => (
                bridge.lanes(id)?,
                bridge.labels(id)?,
                bridge.modules(id)?,
                bridge.tasks(id)?,
                bridge.blocked_task_ids(id)?.into_iter().collect(),
                bridge.project_repository(id)?,
            ),
            None => Default::default(),
        };

        Ok(Self {
            projects,
            selected_project_id,
            lanes,
            labels,
            modules,
            tasks,
            blocked,
            repository,
            selected_task_id: None,
            data_version,
            error: None,
        })
    }

    fn is_coherent(&self) -> bool {
        let has_lane = |task: &Task| self.lanes.iter().any(|lane| lane.id == task.lane_id);
        self.tasks.iter().all(has_lane)
    }

    /// Takes over a task that the core has just stored. One that was moved went to the end of its
    /// lane.
    pub fn adopt(&mut self, task: Task) {
        let Some(at) = self.tasks.iter().position(|known| known.id == task.id) else {
            return;
        };
        if self.tasks[at].lane_id == task.lane_id {
            self.tasks[at] = task;
        } else {
            self.tasks.remove(at);
            self.tasks.push(task);
        }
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
}

pub fn display_task_id(project_key: &str, number: i64) -> String {
    format!("{project_key}-{number}")
}

/// As Git shortens an id.
pub fn short_commit(id: &str) -> String {
    id.chars().take(7).collect()
}

pub fn format_version_stamp(app_version: &str, abi_version: u32, blood_build: &str) -> String {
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
    /// The task has edits that are only in this window.
    Unsaved,
    /// Another task has to be finished first.
    Blocked,
    Priority(Priority),
    Label {
        name: String,
        color: String,
    },
    Module(String),
    Due {
        date: String,
        state: DueState,
    },
    /// The agent that holds the task. It is blocked when it can't go on, whatever the reason.
    Agent {
        name: String,
        blocked: bool,
    },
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
    if task.agent_session.holds() {
        chips.push(Chip::Agent {
            name: agent_name(task),
            blocked: task.agent_session == AgentSession::Blocked,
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
        Chip::Unsaved => "Not saved: it has edits that are only in this window".to_string(),
        Chip::Blocked => "Blocked".to_string(),
        Chip::Priority(priority) => format!("Priority: {}", priority.label()),
        Chip::Label { name, .. } => format!("Label: {name}"),
        Chip::Module(name) => format!("Module: {name}"),
        Chip::Due { date, state } => match state {
            DueState::Later => format!("Due {date}"),
            DueState::Today => format!("Due today, {date}"),
            DueState::Overdue => format!("Overdue since {date}"),
        },
        Chip::Agent { name, blocked } if *blocked => format!("Held by {name}, blocked"),
        Chip::Agent { name, .. } => format!("Held by {name}"),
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

/// Everything that a card shows. A card is changed only when this is.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CardView {
    pub task_id: String,
    pub id: String,
    pub kind: TaskKind,
    pub title: String,
    pub chips: Vec<Chip>,
    pub done: bool,
    pub selected: bool,
    pub name: String,
}

impl BoardState {
    /// The cards of a lane from top to bottom. `unsaved` are the tasks with unsaved edits.
    pub fn card_views(&self, lane: &Lane, today: &str, unsaved: &[String]) -> Vec<CardView> {
        let Some(project) = self.active_project() else {
            return Vec::new();
        };
        let view = |task: &Task| {
            let mut chips = card_chips(task, &self.labels, &self.modules, today);
            if self.blocked.contains(&task.id) {
                chips.insert(0, Chip::Blocked);
            }
            if unsaved.contains(&task.id) {
                chips.insert(0, Chip::Unsaved);
            }
            CardView {
                task_id: task.id.clone(),
                id: display_task_id(&project.key, task.number),
                kind: task.kind,
                title: task.title.clone(),
                done: is_task_done(task) || lane.status == TaskStatus::Done,
                selected: self.selected_task_id.as_ref() == Some(&task.id),
                name: card_name(&project.key, task, &chips),
                chips,
            }
        };
        self.tasks_in_lane(&lane.id).into_iter().map(view).collect()
    }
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::bridge::LinkKind;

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
            agent_session: AgentSession::None,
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

        assert_eq!(state.tasks_in_lane(&todo_lane_id).len(), 2);
        assert_eq!(state.tasks_in_lane(&done_lane_id).len(), 0);
        let grouped_ids: Vec<&str> = state
            .tasks_in_lane(&todo_lane_id)
            .into_iter()
            .map(|t| t.id.as_str())
            .collect();
        assert_eq!(grouped_ids, vec![t1.id.as_str(), t2.id.as_str()]);

        bridge.move_task(&t1.id, &done_lane_id, 0).expect("move");
        state.refresh_from(&bridge).expect("refresh after save");
        assert_eq!(state.tasks_in_lane(&todo_lane_id).len(), 1);
        assert_eq!(state.tasks_in_lane(&done_lane_id).len(), 1);

        // Archiving the selected task clears selected_task_id on refresh.
        bridge.archive_task(&t1.id).expect("archive");
        state.refresh_from(&bridge).expect("refresh after archive");
        assert!(state.selected_task_id.is_none());
        assert_eq!(state.tasks_in_lane(&done_lane_id).len(), 0);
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
    fn a_card_view_differs_only_where_the_card_does() {
        let bridge = Bridge::open("").expect("open in-memory core");
        let project = bridge.create_project("Views", None).unwrap();
        let mut state = BoardState::default();
        state.refresh_from(&bridge).unwrap();
        let lane = state.lanes[1].clone();
        let first = bridge.create_task(&lane.id, "First", false).unwrap();
        let second = bridge.create_task(&lane.id, "Second", false).unwrap();
        state.refresh_from(&bridge).unwrap();
        let views =
            |state: &BoardState, unsaved: &[String]| state.card_views(&lane, "2026-12-29", unsaved);
        let before = views(&state, &[]);
        assert_eq!(before.len(), 2);

        // Notes are not on the card.
        let mut edited = first.clone();
        edited.notes = "Long".to_string();
        bridge.update_task_from(&first, &edited).unwrap();
        state.refresh_from(&bridge).unwrap();
        assert_eq!(views(&state, &[]), before);

        let marked = views(&state, std::slice::from_ref(&second.id));
        assert_eq!(marked[0], before[0]);
        assert_eq!(marked[1].chips, [Chip::Unsaved]);
        assert!(marked[1].name.contains("Not saved"));

        // Only the card of the blocked task changes, and it is free again when the other is done.
        let link = bridge
            .create_item_link(&first.id, LinkKind::Blocks, &second.id)
            .unwrap();
        state.refresh_from(&bridge).unwrap();
        let blocked = views(&state, std::slice::from_ref(&second.id));
        assert_eq!(blocked[0], before[0]);
        assert_eq!(blocked[1].chips, [Chip::Unsaved, Chip::Blocked]);
        assert_eq!(views(&state, &[])[1].name, "VIE-2, Task: Second. Blocked");
        let done = state.lanes[3].id.clone();
        bridge.move_task(&first.id, &done, 0).unwrap();
        state.refresh_from(&bridge).unwrap();
        assert!(state.blocked.is_empty());
        bridge.delete_item_link(&link.id).unwrap();

        // A project that is gone leaves no card behind.
        bridge
            .call_raw(
                "set_project_archived",
                Some(&serde_json::json!({"id": project.id, "archived": true}).to_string()),
            )
            .unwrap();
        state.refresh_from(&bridge).unwrap();
        assert!(state.active_project().is_none());
        assert!(views(&state, &[]).is_empty());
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

        // An agent that is stuck is something else than a task that waits for another one.
        task.agent = "codex".to_string();
        task.agent_session = AgentSession::Blocked;
        task.due_date = None;
        let mut chips = card_chips(&task, &[], &[], "2026-12-29");
        let blocked = Chip::Agent {
            name: "codex".to_string(),
            blocked: true,
        };
        assert_eq!(chips, [Chip::Priority(Priority::Urgent), blocked]);
        chips.insert(0, Chip::Blocked);
        assert_eq!(
            card_name("OB", &task, &chips),
            "OB-2, Bug: Task 2. Blocked. Priority: Urgent. Held by codex, blocked"
        );
        task.agent_session = AgentSession::Working;
        let chips = card_chips(&task, &[], &[], "2026-12-29");
        assert_eq!(chip_description(&chips[1]), "Held by codex");
        for session in [AgentSession::Idle, AgentSession::None] {
            task.agent_session = session;
            assert_eq!(card_chips(&task, &[], &[], "2026-12-29").len(), 1);
        }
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
