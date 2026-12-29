use crate::bridge::{Bridge, BridgeError, Lane, Priority, Project, Task, TaskKind, TaskStatus};

#[derive(Debug, Default)]
pub struct BoardState {
    pub projects: Vec<Project>,
    pub selected_project_id: Option<String>,
    pub lanes: Vec<Lane>,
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

        let (lanes, tasks) = match &selected_project_id {
            Some(project_id) => (bridge.lanes(project_id)?, bridge.tasks(project_id)?),
            None => (Vec::new(), Vec::new()),
        };

        let selected_task_id = self
            .selected_task_id
            .as_ref()
            .filter(|id| tasks.iter().any(|t| &t.id == *id))
            .cloned();

        self.projects = projects;
        self.selected_project_id = selected_project_id;
        self.lanes = lanes;
        self.tasks = tasks;
        self.selected_task_id = selected_task_id;
        self.data_version = data_version;
        Ok(())
    }

    pub fn active_project(&self) -> Option<&Project> {
        let id = self.selected_project_id.as_deref()?;
        self.projects.iter().find(|p| p.id == id)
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

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BadgeChip {
    pub label: String,
    pub css_class: &'static str,
}

pub fn lane_status_css_class(status: TaskStatus) -> &'static str {
    match status {
        TaskStatus::Backlog => "bb-status-backlog",
        TaskStatus::Todo => "bb-status-todo",
        TaskStatus::Doing => "bb-status-doing",
        TaskStatus::Done => "bb-status-done",
    }
}

pub fn priority_badge_css_class(priority: Priority) -> &'static str {
    match priority {
        Priority::Urgent => "bb-badge-urgent",
        Priority::High => "bb-badge-high",
        Priority::Medium | Priority::Low | Priority::NoPriority => "bb-badge-neutral",
    }
}

pub fn kind_badge_css_class(kind: TaskKind) -> &'static str {
    match kind {
        TaskKind::Bug => "bb-badge-bug",
        TaskKind::Feature | TaskKind::Improvement | TaskKind::Task => "bb-badge-neutral",
    }
}

pub fn is_task_done(task: &Task) -> bool {
    task.status == TaskStatus::Done || task.completed_at.is_some()
}

pub fn task_badge_chips(task: &Task) -> Vec<BadgeChip> {
    let mut chips = Vec::new();
    if !task.priority.is_default() {
        chips.push(BadgeChip {
            label: task.priority.label().to_string(),
            css_class: priority_badge_css_class(task.priority),
        });
    }
    if !task.kind.is_default() {
        chips.push(BadgeChip {
            label: task.kind.label().to_string(),
            css_class: kind_badge_css_class(task.kind),
        });
    }
    if let Some(due) = task.due_date.as_deref().filter(|d| !d.is_empty()) {
        chips.push(BadgeChip {
            label: format!("Due {due}"),
            css_class: "bb-badge-due",
        });
    }
    chips
}

#[allow(dead_code)]
pub fn task_badges(task: &Task) -> Vec<String> {
    task_badge_chips(task)
        .into_iter()
        .map(|chip| chip.label)
        .collect()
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
    fn task_badges_omit_defaults_and_include_non_defaults() {
        let plain = sample_task(
            "t1",
            "l1",
            1,
            Priority::NoPriority,
            TaskKind::Task,
            None,
        );
        assert!(task_badges(&plain).is_empty());

        let rich = sample_task(
            "t2",
            "l1",
            2,
            Priority::Urgent,
            TaskKind::Bug,
            Some("2026-11-15"),
        );
        assert_eq!(task_badges(&rich), vec!["Urgent", "Bug", "Due 2026-11-15"]);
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

    #[test]
    fn semantic_css_classes_cover_all_statuses_priorities_and_kinds() {
        assert_eq!(lane_status_css_class(TaskStatus::Backlog), "bb-status-backlog");
        assert_eq!(lane_status_css_class(TaskStatus::Todo), "bb-status-todo");
        assert_eq!(lane_status_css_class(TaskStatus::Doing), "bb-status-doing");
        assert_eq!(lane_status_css_class(TaskStatus::Done), "bb-status-done");

        assert_eq!(priority_badge_css_class(Priority::Urgent), "bb-badge-urgent");
        assert_eq!(priority_badge_css_class(Priority::High), "bb-badge-high");
        assert_eq!(priority_badge_css_class(Priority::Medium), "bb-badge-neutral");
        assert_eq!(priority_badge_css_class(Priority::Low), "bb-badge-neutral");
        assert_eq!(priority_badge_css_class(Priority::NoPriority), "bb-badge-neutral");

        assert_eq!(kind_badge_css_class(TaskKind::Bug), "bb-badge-bug");
        assert_eq!(kind_badge_css_class(TaskKind::Feature), "bb-badge-neutral");
        assert_eq!(kind_badge_css_class(TaskKind::Improvement), "bb-badge-neutral");
        assert_eq!(kind_badge_css_class(TaskKind::Task), "bb-badge-neutral");
    }

    #[test]
    fn task_badge_chips_assign_semantic_classes_and_skip_defaults() {
        let plain = sample_task("t1", "l1", 1, Priority::NoPriority, TaskKind::Task, Some(""));
        assert!(task_badge_chips(&plain).is_empty());

        let urgent_bug = sample_task(
            "t2",
            "l1",
            2,
            Priority::Urgent,
            TaskKind::Bug,
            Some("2026-12-31"),
        );
        assert_eq!(
            task_badge_chips(&urgent_bug),
            vec![
                BadgeChip {
                    label: "Urgent".to_string(),
                    css_class: "bb-badge-urgent",
                },
                BadgeChip {
                    label: "Bug".to_string(),
                    css_class: "bb-badge-bug",
                },
                BadgeChip {
                    label: "Due 2026-12-31".to_string(),
                    css_class: "bb-badge-due",
                },
            ]
        );

        let high_feature = sample_task("t3", "l1", 3, Priority::High, TaskKind::Feature, None);
        assert_eq!(
            task_badge_chips(&high_feature),
            vec![
                BadgeChip {
                    label: "High".to_string(),
                    css_class: "bb-badge-high",
                },
                BadgeChip {
                    label: "Feature".to_string(),
                    css_class: "bb-badge-neutral",
                },
            ]
        );

        let medium_improvement = sample_task(
            "t4",
            "l1",
            4,
            Priority::Medium,
            TaskKind::Improvement,
            None,
        );
        assert_eq!(
            task_badge_chips(&medium_improvement),
            vec![
                BadgeChip {
                    label: "Medium".to_string(),
                    css_class: "bb-badge-neutral",
                },
                BadgeChip {
                    label: "Improvement".to_string(),
                    css_class: "bb-badge-neutral",
                },
            ]
        );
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
