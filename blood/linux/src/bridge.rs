use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use std::cell::Cell;
use std::ffi::{CStr, CString, c_char};
use std::fmt;
use std::os::unix::fs::MetadataExt;
use std::ptr;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

pub const EXPECTED_ABI_VERSION: u32 = 1;

/// What the person has to know when the core has stopped in the middle of something.
pub const STOPPED: &str = "Bloody Board can't use the data file any more. What you typed is still in the \
     window: copy it, start Bloody Board again, and check whether your last change was saved.";

enum BloodStore {}

#[link(name = "bloody_board_core")]
unsafe extern "C" {
    fn bloody_board_core_abi_version() -> u32;
    fn bloody_board_core_open(
        location: *const c_char,
        error: *mut *const c_char,
    ) -> *mut BloodStore;
    fn bloody_board_core_call(
        store: *const BloodStore,
        method: *const c_char,
        arguments_json: *const c_char,
    ) -> *const c_char;
    fn bloody_board_core_close(store: *mut BloodStore);
    fn bloody_board_core_string_free(text: *const c_char);
    fn blood_last_trap_code() -> i32;
    fn blood_last_trap_msg() -> *const c_char;
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum TaskStatus {
    Backlog,
    Todo,
    Doing,
    Done,
}

impl TaskStatus {
    pub const CREATABLE: [TaskStatus; 3] = [TaskStatus::Todo, TaskStatus::Doing, TaskStatus::Done];

    pub fn label(self) -> &'static str {
        match self {
            TaskStatus::Backlog => "Backlog",
            TaskStatus::Todo => "To Do",
            TaskStatus::Doing => "In Progress",
            TaskStatus::Done => "Done",
        }
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Priority {
    #[default]
    #[serde(rename = "none", alias = "normal")]
    NoPriority,
    Low,
    Medium,
    High,
    Urgent,
}

impl Priority {
    pub const ALL: [Priority; 5] = [
        Priority::NoPriority,
        Priority::Low,
        Priority::Medium,
        Priority::High,
        Priority::Urgent,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Priority::NoPriority => "None",
            Priority::Low => "Low",
            Priority::Medium => "Medium",
            Priority::High => "High",
            Priority::Urgent => "Urgent",
        }
    }

    pub fn is_default(self) -> bool {
        self == Priority::NoPriority
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum TaskKind {
    #[default]
    Task,
    Bug,
    Feature,
    Improvement,
}

impl TaskKind {
    pub const ALL: [TaskKind; 4] = [
        TaskKind::Task,
        TaskKind::Bug,
        TaskKind::Feature,
        TaskKind::Improvement,
    ];

    pub fn label(self) -> &'static str {
        match self {
            TaskKind::Task => "Task",
            TaskKind::Bug => "Bug",
            TaskKind::Feature => "Feature",
            TaskKind::Improvement => "Improvement",
        }
    }
}

/// What the agent of a task is doing with it.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum AgentSession {
    /// No agent ever had the task, or its claim ended with the task.
    #[default]
    #[serde(rename = "")]
    None,
    Working,
    Blocked,
    /// It handed the task back.
    Idle,
}

impl AgentSession {
    /// Whether the agent holds the task, so that no other one can claim it.
    pub fn holds(self) -> bool {
        matches!(self, AgentSession::Working | AgentSession::Blocked)
    }

    pub fn label(self) -> &'static str {
        match self {
            AgentSession::None => "",
            AgentSession::Working => "Working",
            AgentSession::Blocked => "Blocked",
            AgentSession::Idle => "Idle",
        }
    }
}

fn default_theme_mode() -> String {
    "auto".to_string()
}

fn default_theme_intensity() -> i64 {
    50
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Project {
    pub id: String,
    pub name: String,
    pub key: String,
    #[serde(default)]
    pub notes: String,
    #[serde(default)]
    pub archived: bool,
    pub sort_order: i64,
    pub created_at: i64,
    #[serde(default)]
    pub icon: String,
    #[serde(default)]
    pub color: String,
    #[serde(default)]
    pub theme_colors: Vec<String>,
    #[serde(default = "default_theme_mode")]
    pub theme_mode: String,
    #[serde(default = "default_theme_intensity")]
    pub theme_intensity: i64,
    #[serde(default)]
    pub theme_grain: i64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Lane {
    pub id: String,
    pub project_id: String,
    pub name: String,
    pub status: TaskStatus,
    pub sort_order: i64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Task {
    pub id: String,
    pub project_id: String,
    pub lane_id: String,
    pub number: i64,
    pub title: String,
    #[serde(default)]
    pub notes: String,
    pub status: TaskStatus,
    #[serde(default)]
    pub priority: Priority,
    #[serde(default)]
    pub due_date: Option<String>,
    pub sort_order: i64,
    pub created_at: i64,
    #[serde(default)]
    pub completed_at: Option<i64>,
    #[serde(default)]
    pub label_ids: Vec<String>,
    #[serde(default)]
    pub kind: TaskKind,
    #[serde(default)]
    pub cycle_id: Option<String>,
    #[serde(default)]
    pub module_id: Option<String>,
    #[serde(default)]
    pub commit_id: Option<String>,
    #[serde(default)]
    pub commit_date: Option<String>,
    #[serde(default)]
    pub archived_at: Option<i64>,
    /// Who holds it, or had it last. Any text, if another program has put it there.
    #[serde(default)]
    pub agent: String,
    #[serde(default)]
    pub agent_session: AgentSession,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct Label {
    pub id: String,
    pub name: String,
    /// A colour name such as `blue`.
    pub color: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct Module {
    pub id: String,
    pub name: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum LinkKind {
    /// The source blocks the target.
    Blocks,
    Relates,
    /// The target is a text: a URL or a file path.
    Evidence,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct ItemLink {
    pub id: String,
    pub source_item: String,
    pub kind: LinkKind,
    pub target_item: Option<String>,
    pub target_ref: Option<String>,
}

/// What a search found. The core's answer has modules too, which the app has no way to open yet.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct SearchResults {
    pub projects: Vec<Project>,
    /// Best match first.
    pub tasks: Vec<Task>,
}

/// One history entry of a task, project, lane, label or module.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct Change {
    /// The argument of `restore_change` and `undo_change`.
    pub change: String,
    pub item: String,
    pub item_id: String,
    pub at: i64,
    pub field: String,
    pub old_value: String,
    pub new_value: String,
    /// Empty for the person using this app.
    pub actor: String,
    pub outcome: String,
    #[allow(dead_code)] // No screen shows it.
    pub reason: String,
    /// Whether `restore_change` would succeed now.
    #[cfg_attr(not(test), allow(dead_code))]
    pub restorable: bool,
    /// Whether `undo_change` would succeed now.
    pub undoable: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BridgeError {
    pub kind: String,
    pub message: String,
    // Context of a checked-save field conflict; empty for every other error.
    #[serde(default)]
    pub id: Option<String>,
    #[serde(default)]
    pub fields: Vec<String>,
    #[serde(default)]
    pub current: Option<Box<Task>>,
}

impl BridgeError {
    pub fn local(kind: impl Into<String>, message: impl Into<String>) -> Self {
        Self {
            kind: kind.into(),
            message: message.into(),
            id: None,
            fields: Vec::new(),
            current: None,
        }
    }
}

impl fmt::Display for BridgeError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}: {}", self.kind, self.message)
    }
}

impl std::error::Error for BridgeError {}

/// The device and inode of a file.
pub type FileId = (u64, u64);

/// The file that `location` leads to now.
pub fn file_at(location: &str) -> Option<FileId> {
    let found = std::fs::metadata(location).ok()?;
    Some((found.dev(), found.ino()))
}

/// One open core. It stays on the thread that opened it, because what the core says about a trap
/// belongs to the thread of the call.
pub struct Bridge {
    handle: *mut BloodStore,
    location: String,
    lost: Cell<bool>,
    stop: Arc<AtomicBool>,
}

impl Bridge {
    pub fn abi_version() -> u32 {
        unsafe { bloody_board_core_abi_version() }
    }

    pub fn open(location: &str) -> Result<Self, BridgeError> {
        let abi = Self::abi_version();
        if abi != EXPECTED_ABI_VERSION {
            return Err(BridgeError::local(
                "bad_call",
                format!(
                    "Unsupported Blood core ABI version {abi}; expected {EXPECTED_ABI_VERSION}."
                ),
            ));
        }
        let path = CString::new(location).map_err(|_| {
            BridgeError::local("bad_call", "The store location contains a NUL byte.")
        })?;
        let mut error = ptr::null();
        let handle = unsafe { bloody_board_core_open(path.as_ptr(), &mut error) };
        if handle.is_null() {
            let message = unsafe { take_error(error) }
                .unwrap_or_else(|| "The Blood core could not be opened.".to_string());
            return Err(BridgeError::local("storage", message));
        }
        if !error.is_null() {
            // A successful open does not normally return an error, but do not leak one if a
            // future adapter does so.
            unsafe { bloody_board_core_string_free(error) };
        }
        Ok(Self {
            handle,
            location: location.to_string(),
            lost: Cell::new(false),
            stop: Arc::default(),
        })
    }

    pub fn location(&self) -> &str {
        &self.location
    }

    /// The file that the location leads to now.
    pub fn file(&self) -> Option<FileId> {
        file_at(&self.location)
    }

    /// Once `stop` is set, further calls fail at once.
    pub fn stop_with(&mut self, stop: Arc<AtomicBool>) {
        self.stop = stop;
    }

    /// Whether a call ended without an answer. The core has given up the store then, and every later
    /// call would fail.
    pub fn is_lost(&self) -> bool {
        self.lost.get()
    }

    pub fn call_raw(&self, method: &str, arguments: Option<&str>) -> Result<String, String> {
        let method =
            CString::new(method).map_err(|_| "The method contains a NUL byte.".to_string())?;
        let arguments = arguments
            .map(CString::new)
            .transpose()
            .map_err(|_| "The arguments contain a NUL byte.".to_string())?;
        let arguments_ptr = arguments
            .as_ref()
            .map_or(ptr::null(), |value| value.as_ptr());
        let answer = unsafe { bloody_board_core_call(self.handle, method.as_ptr(), arguments_ptr) };
        if answer.is_null() {
            self.lost.set(true);
            let trap = unsafe { blood_last_trap_code() };
            let message = if trap == 0 {
                "The Blood core returned no response".to_string()
            } else {
                let detail = unsafe { blood_last_trap_msg() };
                if detail.is_null() {
                    format!("The Blood core trapped with code {trap}")
                } else {
                    format!(
                        "The Blood core trapped: {}",
                        unsafe { CStr::from_ptr(detail) }.to_string_lossy()
                    )
                }
            };
            return Err(message);
        }
        let text = unsafe { CStr::from_ptr(answer) }
            .to_string_lossy()
            .into_owned();
        unsafe { bloody_board_core_string_free(answer) };
        if text.starts_with("{\"error\":") {
            Err(text)
        } else {
            Ok(text)
        }
    }

    fn call_typed<A: Serialize, R: DeserializeOwned>(
        &self,
        method: &str,
        arguments: Option<&A>,
    ) -> Result<R, BridgeError> {
        if self.stop.load(Ordering::Relaxed) {
            return Err(BridgeError::local("storage", "Bloody Board is closing."));
        }
        let args_json = match arguments {
            Some(args) => Some(serde_json::to_string(args).map_err(|err| {
                BridgeError::local(
                    "bad_call",
                    format!("Failed to encode '{method}' args: {err}"),
                )
            })?),
            None => None,
        };
        let raw = match self.call_raw(method, args_json.as_deref()) {
            Ok(text) => text,
            Err(text) => {
                if let Some(envelope) = parse_error_envelope(&text) {
                    return Err(envelope);
                }
                if self.is_lost() {
                    return Err(BridgeError::local("panic", format!("{text}. {STOPPED}")));
                }
                return Err(BridgeError::local("panic", text));
            }
        };
        decode_ok_envelope(method, &raw)
    }

    pub fn data_version(&self) -> Result<u64, BridgeError> {
        self.call_typed::<(), u64>("data_version", None)
    }

    pub fn projects(&self, include_archived: bool) -> Result<Vec<Project>, BridgeError> {
        #[derive(Serialize)]
        struct Args {
            include_archived: bool,
        }
        self.call_typed("projects", Some(&Args { include_archived }))
    }

    pub fn suggest_project_key(&self, name: &str) -> Result<String, BridgeError> {
        #[derive(Serialize)]
        struct Args<'a> {
            name: &'a str,
        }
        self.call_typed("suggest_project_key", Some(&Args { name }))
    }

    pub fn create_project(&self, name: &str, key: Option<&str>) -> Result<Project, BridgeError> {
        #[derive(Serialize)]
        struct Args<'a> {
            name: &'a str,
            #[serde(skip_serializing_if = "Option::is_none")]
            key: Option<&'a str>,
        }
        self.call_typed("create_project", Some(&Args { name, key }))
    }

    pub fn lanes(&self, project_id: &str) -> Result<Vec<Lane>, BridgeError> {
        #[derive(Serialize)]
        struct Args<'a> {
            project_id: &'a str,
        }
        self.call_typed("lanes", Some(&Args { project_id }))
    }

    pub fn create_lane(
        &self,
        project_id: &str,
        name: &str,
        status: TaskStatus,
    ) -> Result<Lane, BridgeError> {
        #[derive(Serialize)]
        struct Args<'a> {
            project_id: &'a str,
            name: &'a str,
            status: TaskStatus,
        }
        self.call_typed(
            "create_lane",
            Some(&Args {
                project_id,
                name,
                status,
            }),
        )
    }

    pub fn tasks(&self, project_id: &str) -> Result<Vec<Task>, BridgeError> {
        #[derive(Serialize)]
        struct Args<'a> {
            project_id: &'a str,
        }
        self.call_typed("tasks", Some(&Args { project_id }))
    }

    pub fn archived_tasks(&self, project_id: &str) -> Result<Vec<Task>, BridgeError> {
        #[derive(Serialize)]
        struct Args<'a> {
            project_id: &'a str,
        }
        self.call_typed("archived_tasks", Some(&Args { project_id }))
    }

    /// One task, also when it is archived.
    pub fn task(&self, id: &str) -> Result<Option<Task>, BridgeError> {
        #[derive(Serialize)]
        struct Args<'a> {
            id: &'a str,
        }
        self.call_typed("task", Some(&Args { id }))
    }

    /// `limit` is for the tasks.
    pub fn search(&self, query: &str, limit: u32) -> Result<SearchResults, BridgeError> {
        #[derive(Serialize)]
        struct Args<'a> {
            query: &'a str,
            limit: u32,
        }
        self.call_typed("search", Some(&Args { query, limit }))
    }

    /// The links with this task at either end, oldest first.
    pub fn item_links(&self, task_id: &str) -> Result<Vec<ItemLink>, BridgeError> {
        #[derive(Serialize)]
        struct Args<'a> {
            task_id: &'a str,
        }
        self.call_typed("item_links", Some(&Args { task_id }))
    }

    /// `target` is a task's id, or a text for evidence.
    pub fn create_item_link(
        &self,
        source_item: &str,
        kind: LinkKind,
        target: &str,
    ) -> Result<ItemLink, BridgeError> {
        #[derive(Serialize)]
        struct Args<'a> {
            source_item: &'a str,
            kind: LinkKind,
            target_item: Option<&'a str>,
            target_ref: Option<&'a str>,
        }
        let evidence = kind == LinkKind::Evidence;
        self.call_typed(
            "create_item_link",
            Some(&Args {
                source_item,
                kind,
                target_item: (!evidence).then_some(target),
                target_ref: evidence.then_some(target),
            }),
        )
    }

    pub fn delete_item_link(&self, id: &str) -> Result<(), BridgeError> {
        #[derive(Serialize)]
        struct Args<'a> {
            id: &'a str,
        }
        self.call_typed("delete_item_link", Some(&Args { id }))
    }

    /// The project's Git repository on this computer. Empty without one.
    pub fn project_repository(&self, project_id: &str) -> Result<String, BridgeError> {
        #[derive(Serialize)]
        struct Args<'a> {
            project_id: &'a str,
        }
        self.call_typed("project_repository", Some(&Args { project_id }))
    }

    /// Links the project to the working tree that `path` is in, or to none if it is empty.
    pub fn set_project_repository(&self, project_id: &str, path: &str) -> Result<(), BridgeError> {
        #[derive(Serialize)]
        struct Args<'a> {
            project_id: &'a str,
            path: &'a str,
        }
        self.call_typed("set_project_repository", Some(&Args { project_id, path }))
    }

    /// The open tasks of a project that an open task blocks.
    pub fn blocked_task_ids(&self, project_id: &str) -> Result<Vec<String>, BridgeError> {
        #[derive(Serialize)]
        struct Args<'a> {
            project_id: &'a str,
        }
        self.call_typed("blocked_task_ids", Some(&Args { project_id }))
    }

    pub fn labels(&self, project_id: &str) -> Result<Vec<Label>, BridgeError> {
        #[derive(Serialize)]
        struct Args<'a> {
            project_id: &'a str,
        }
        self.call_typed("labels", Some(&Args { project_id }))
    }

    pub fn modules(&self, project_id: &str) -> Result<Vec<Module>, BridgeError> {
        #[derive(Serialize)]
        struct Args<'a> {
            project_id: &'a str,
        }
        self.call_typed("modules", Some(&Args { project_id }))
    }

    pub fn create_task(
        &self,
        lane_id: &str,
        title: &str,
        at_top: bool,
    ) -> Result<Task, BridgeError> {
        #[derive(Serialize)]
        struct Args<'a> {
            lane_id: &'a str,
            title: &'a str,
            at_top: bool,
        }
        self.call_typed(
            "create_task",
            Some(&Args {
                lane_id,
                title,
                at_top,
            }),
        )
    }

    #[cfg_attr(not(test), allow(dead_code))] // The panel saves with `update_task_checked`.
    pub fn update_task_from(&self, base: &Task, edited: &Task) -> Result<Task, BridgeError> {
        #[derive(Serialize)]
        struct Args<'a> {
            base: &'a Task,
            task: &'a Task,
        }
        self.call_typed("update_task_from", Some(&Args { base, task: edited }))
    }

    /// Like `update_task_from`, but refuses with `kind == "conflict"` and `current` set rather
    /// than overwriting another writer's edit to the same field.
    pub fn update_task_checked(&self, base: &Task, edited: &Task) -> Result<Task, BridgeError> {
        #[derive(Serialize)]
        struct Args<'a> {
            base: &'a Task,
            task: &'a Task,
        }
        self.call_typed("update_task_checked", Some(&Args { base, task: edited }))
    }

    pub fn move_task(&self, id: &str, lane_id: &str, index: u32) -> Result<Task, BridgeError> {
        #[derive(Serialize)]
        struct Args<'a> {
            id: &'a str,
            lane_id: &'a str,
            index: u32,
        }
        self.call_typed("move_task", Some(&Args { id, lane_id, index }))
    }

    pub fn archive_task(&self, id: &str) -> Result<Task, BridgeError> {
        #[derive(Serialize)]
        struct Args<'a> {
            id: &'a str,
        }
        self.call_typed("archive_task", Some(&Args { id }))
    }

    /// Hands the task back if `agent` holds it, or whoever does without a name.
    pub fn release_task(&self, id: &str, agent: Option<&str>) -> Result<Task, BridgeError> {
        #[derive(Serialize)]
        struct Args<'a> {
            id: &'a str,
            agent: Option<&'a str>,
        }
        self.call_typed("release_task", Some(&Args { id, agent }))
    }

    /// Records `actor` on every later change through this bridge. Empty for the person using it.
    #[cfg_attr(not(test), allow(dead_code))]
    pub fn set_actor(&self, actor: &str) -> Result<(), BridgeError> {
        #[derive(Serialize)]
        struct Args<'a> {
            actor: &'a str,
        }
        self.call_typed("set_actor", Some(&Args { actor }))
    }

    /// Newest first.
    pub fn task_history(&self, task_id: &str) -> Result<Vec<Change>, BridgeError> {
        #[derive(Serialize)]
        struct Args<'a> {
            task_id: &'a str,
        }
        self.call_typed("task_history", Some(&Args { task_id }))
    }

    /// The changes to a project, its lanes, labels and modules, newest first.
    #[cfg_attr(not(test), allow(dead_code))]
    pub fn project_history(&self, project_id: &str) -> Result<Vec<Change>, BridgeError> {
        #[derive(Serialize)]
        struct Args<'a> {
            project_id: &'a str,
        }
        self.call_typed("project_history", Some(&Args { project_id }))
    }

    /// Makes the value that `change` replaced the value again, as a new edit.
    pub fn undo_change(&self, change: &str) -> Result<(), BridgeError> {
        #[derive(Serialize)]
        struct Args<'a> {
            change: &'a str,
        }
        self.call_typed("undo_change", Some(&Args { change }))
    }

    /// Makes the value that `change` set the value again, as a new edit.
    #[cfg_attr(not(test), allow(dead_code))] // The panel goes back with `undo_change`.
    pub fn restore_change(&self, change: &str) -> Result<(), BridgeError> {
        #[derive(Serialize)]
        struct Args<'a> {
            change: &'a str,
        }
        self.call_typed("restore_change", Some(&Args { change }))
    }
}

impl Drop for Bridge {
    fn drop(&mut self) {
        unsafe { bloody_board_core_close(self.handle) };
    }
}

fn parse_error_envelope(raw: &str) -> Option<BridgeError> {
    #[derive(Deserialize)]
    struct ErrorEnvelope {
        error: BridgeError,
    }
    serde_json::from_str::<ErrorEnvelope>(raw)
        .ok()
        .map(|env| env.error)
}

fn decode_ok_envelope<R: DeserializeOwned>(method: &str, raw: &str) -> Result<R, BridgeError> {
    let value: serde_json::Value = serde_json::from_str(raw).map_err(|err| {
        BridgeError::local("bad_call", format!("Invalid JSON from Blood core: {err}"))
    })?;
    let Some(object) = value.as_object() else {
        return Err(BridgeError::local(
            "bad_call",
            "Blood core returned a non-object JSON response.",
        ));
    };
    if let Some(err_val) = object.get("error") {
        let error: BridgeError = serde_json::from_value(err_val.clone()).map_err(|err| {
            BridgeError::local(
                "bad_call",
                format!("Malformed error envelope from Blood core: {err}"),
            )
        })?;
        return Err(error);
    }
    let Some(ok_val) = object.get("ok") else {
        return Err(BridgeError::local(
            "bad_call",
            format!("Blood core response for '{method}' had neither 'ok' nor 'error'."),
        ));
    };
    serde_json::from_value(ok_val.clone()).map_err(|err| {
        BridgeError::local(
            "bad_call",
            format!("Failed to decode Blood core response for '{method}': {err}"),
        )
    })
}

unsafe fn take_error(error: *const c_char) -> Option<String> {
    if error.is_null() {
        return None;
    }
    let text = unsafe { CStr::from_ptr(error) }
        .to_string_lossy()
        .into_owned();
    unsafe { bloody_board_core_string_free(error) };
    Some(text)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bridge_round_trip_and_error_envelopes() {
        assert_eq!(Bridge::abi_version(), EXPECTED_ABI_VERSION);
        let bridge = Bridge::open("").expect("open in-memory core");
        let created = bridge
            .call_raw("create_project", Some(r#"{"name":"Website"}"#))
            .expect("create project");
        assert!(created.contains(r#""key":"WEB""#), "{created}");
        let projects = bridge
            .call_raw("projects", Some(r#"{"include_archived":false}"#))
            .expect("list projects");
        assert!(projects.contains("Website"), "{projects}");
        let other = Bridge::open("").expect("open independent core");
        let empty = other
            .call_raw("projects", Some(r#"{"include_archived":false}"#))
            .expect("list independent projects");
        assert!(!empty.contains("Website"), "{empty}");
        let preview = bridge
            .call_raw("suggest_project_key", Some(r#"{"name":"Website"}"#))
            .expect("preview key");
        assert!(preview.contains("WEB2"), "{preview}");
        let version = bridge.call_raw("data_version", None).expect("data version");
        assert!(version.contains(r#""ok":1"#), "{version}");

        let unknown = bridge.call_raw("not_a_method", None).unwrap_err();
        assert!(unknown.contains("bad_call"), "{unknown}");
        let malformed = bridge.call_raw("projects", Some("{not json")).unwrap_err();
        assert!(malformed.contains("bad_call"), "{malformed}");
        let unsupported = bridge
            .call_raw("pin_item", Some(r#"{"id":"task-1"}"#))
            .unwrap_err();
        assert!(unsupported.contains("unsupported"), "{unsupported}");
    }

    #[test]
    fn null_and_closed_handles_return_errors_without_traps() {
        let bridge = Bridge::open("").expect("open in-memory core");
        let handle = bridge.handle;
        drop(bridge);
        let method = CString::new("data_version").unwrap();
        let answer = unsafe { bloody_board_core_call(handle, method.as_ptr(), ptr::null()) };
        assert!(!answer.is_null());
        let text = unsafe { CStr::from_ptr(answer) }
            .to_string_lossy()
            .into_owned();
        unsafe { bloody_board_core_string_free(answer) };
        assert!(text.contains("bad_call"), "{text}");
        assert_eq!(unsafe { blood_last_trap_code() }, 0);

        let answer = unsafe { bloody_board_core_call(ptr::null(), method.as_ptr(), ptr::null()) };
        assert!(!answer.is_null());
        let text = unsafe { CStr::from_ptr(answer) }
            .to_string_lossy()
            .into_owned();
        unsafe { bloody_board_core_string_free(answer) };
        assert!(text.contains("bad_call"), "{text}");
        unsafe {
            bloody_board_core_close(ptr::null_mut());
            bloody_board_core_string_free(ptr::null());
        }
    }

    #[test]
    fn null_location_returns_an_owned_error() {
        let mut error = ptr::null();
        let handle = unsafe { bloody_board_core_open(ptr::null(), &mut error) };
        assert!(handle.is_null());
        let message = unsafe { take_error(error) }.expect("owned open error");
        assert!(!message.is_empty());
        assert_eq!(unsafe { blood_last_trap_code() }, 0);
    }

    #[test]
    fn typed_mvp_workflow_end_to_end() {
        let bridge = Bridge::open("").expect("open in-memory core");
        assert_eq!(bridge.data_version().expect("initial version"), 0);
        assert!(bridge.projects(false).expect("initial projects").is_empty());

        // Preview key without mutating store version.
        let suggested = bridge
            .suggest_project_key("Bloody Board")
            .expect("suggest key");
        assert_eq!(suggested, "BB");
        assert_eq!(bridge.data_version().expect("version after preview"), 0);

        // Create project and inspect default lanes.
        let project = bridge
            .create_project("Bloody Board", None)
            .expect("create project");
        assert_eq!(project.key, "BB");
        assert_eq!(project.name, "Bloody Board");

        let default_lanes = bridge.lanes(&project.id).expect("default lanes");
        let names_and_statuses: Vec<(&str, TaskStatus)> = default_lanes
            .iter()
            .map(|lane| (lane.name.as_str(), lane.status))
            .collect();
        assert_eq!(
            names_and_statuses,
            vec![
                ("Backlog", TaskStatus::Backlog),
                ("To Do", TaskStatus::Todo),
                ("In Progress", TaskStatus::Doing),
                ("Done", TaskStatus::Done),
            ]
        );

        // Create custom lane (placed before Done).
        let review_lane = bridge
            .create_lane(&project.id, "In Review", TaskStatus::Doing)
            .expect("create custom lane");
        assert_eq!(review_lane.name, "In Review");
        assert_eq!(review_lane.status, TaskStatus::Doing);

        let lanes = bridge.lanes(&project.id).expect("lanes after create");
        let lane_names: Vec<&str> = lanes.iter().map(|l| l.name.as_str()).collect();
        assert_eq!(
            lane_names,
            vec!["Backlog", "To Do", "In Progress", "In Review", "Done"]
        );
        let todo_lane = &lanes[1];
        let done_lane = &lanes[4];

        // Create tasks and check lane grouping and numbering.
        let first = bridge
            .create_task(&todo_lane.id, "Wire typed bridge", false)
            .expect("create first task");
        assert_eq!(first.number, 1);
        assert_eq!(first.status, TaskStatus::Todo);
        assert_eq!(first.priority, Priority::NoPriority);
        assert_eq!(first.kind, TaskKind::Task);
        assert!(first.completed_at.is_none());

        let second = bridge
            .create_task(&todo_lane.id, "Build GTK4 board", false)
            .expect("create second task");
        assert_eq!(second.number, 2);

        let third = bridge
            .create_task(&review_lane.id, "Review edge cases", true)
            .expect("create review task");
        assert_eq!(third.number, 3);
        assert_eq!(third.status, TaskStatus::Doing);

        let all_tasks = bridge.tasks(&project.id).expect("list project tasks");
        assert_eq!(all_tasks.len(), 3);
        let todo_ids: Vec<&str> = all_tasks
            .iter()
            .filter(|t| t.lane_id == todo_lane.id)
            .map(|t| t.id.as_str())
            .collect();
        assert_eq!(todo_ids, vec![first.id.as_str(), second.id.as_str()]);
        let review_ids: Vec<&str> = all_tasks
            .iter()
            .filter(|t| t.lane_id == review_lane.id)
            .map(|t| t.id.as_str())
            .collect();
        assert_eq!(review_ids, vec![third.id.as_str()]);

        // Update task via update_task_from.
        let mut edited = first.clone();
        edited.title = "Wire typed Blood bridge".to_string();
        edited.notes = "Includes typed models and error envelopes.".to_string();
        edited.priority = Priority::High;
        edited.kind = TaskKind::Feature;
        edited.due_date = Some("2026-12-31".to_string());
        let updated = bridge
            .update_task_from(&first, &edited)
            .expect("update task from base");
        assert_eq!(updated.title, "Wire typed Blood bridge");
        assert_eq!(updated.notes, "Includes typed models and error envelopes.");
        assert_eq!(updated.priority, Priority::High);
        assert_eq!(updated.kind, TaskKind::Feature);
        assert_eq!(updated.due_date.as_deref(), Some("2026-12-31"));

        // Invalid due date returns structured invalid_input error without mutating store.
        let version_before_invalid = bridge.data_version().expect("version before invalid");
        let mut invalid_edit = updated.clone();
        invalid_edit.title = "Should not persist".to_string();
        invalid_edit.due_date = Some("2026-02-30".to_string());
        let err = bridge
            .update_task_from(&updated, &invalid_edit)
            .unwrap_err();
        assert_eq!(err.kind, "invalid_input", "{err}");
        assert_eq!(
            bridge.data_version().expect("version after invalid"),
            version_before_invalid
        );
        let reloaded_tasks = bridge.tasks(&project.id).expect("tasks after invalid");
        let still_original = reloaded_tasks
            .iter()
            .find(|t| t.id == updated.id)
            .expect("task still present");
        assert_eq!(still_original.title, "Wire typed Blood bridge");
        assert_eq!(still_original.due_date.as_deref(), Some("2026-12-31"));

        // Move task to Done lane and verify status + completed_at.
        let moved = bridge
            .move_task(&updated.id, &done_lane.id, 0)
            .expect("move task to Done");
        assert_eq!(moved.lane_id, done_lane.id);
        assert_eq!(moved.status, TaskStatus::Done);
        assert!(moved.completed_at.is_some());

        // Clearing due_date via update_task_from persists as None.
        let mut cleared_due = moved.clone();
        cleared_due.due_date = None;
        let without_due = bridge
            .update_task_from(&moved, &cleared_due)
            .expect("clear due_date");
        assert_eq!(without_due.due_date, None);

        // Explicit project key creation works alongside auto-suggested keys.
        let custom_key_project = bridge
            .create_project("Custom Key", Some("ckp"))
            .expect("create project with explicit key");
        assert_eq!(custom_key_project.key, "CKP");

        // Archive task and verify it is removed from active tasks.
        let archived = bridge.archive_task(&without_due.id).expect("archive task");
        assert!(archived.archived_at.is_some());
        let active_after_archive = bridge.tasks(&project.id).expect("active tasks");
        assert_eq!(active_after_archive.len(), 2);
        assert!(active_after_archive.iter().all(|t| t.id != without_due.id));
    }

    #[test]
    fn invalid_inputs_return_structured_errors_without_mutation() {
        let bridge = Bridge::open("").expect("open in-memory core");
        let blank_project = bridge.create_project("   ", None).unwrap_err();
        assert_eq!(blank_project.kind, "invalid_input");
        assert_eq!(bridge.data_version().unwrap(), 0);

        let project = bridge.create_project("Alpha", None).unwrap();
        let lanes = bridge.lanes(&project.id).unwrap();
        let version = bridge.data_version().unwrap();

        let backlog_err = bridge
            .create_lane(&project.id, "Second Backlog", TaskStatus::Backlog)
            .unwrap_err();
        assert_eq!(backlog_err.kind, "invalid_input");

        let blank_lane_err = bridge
            .create_lane(&project.id, "  ", TaskStatus::Todo)
            .unwrap_err();
        assert_eq!(blank_lane_err.kind, "invalid_input");

        let blank_task_err = bridge.create_task(&lanes[1].id, "", false).unwrap_err();
        assert_eq!(blank_task_err.kind, "invalid_input");

        assert_eq!(bridge.data_version().unwrap(), version);
    }

    #[test]
    fn update_task_checked_reports_field_conflicts_and_keeps_mine() {
        let bridge = Bridge::open("").expect("open in-memory core");
        let project = bridge.create_project("Checked", None).unwrap();
        let lanes = bridge.lanes(&project.id).unwrap();
        let base = bridge.create_task(&lanes[1].id, "Initial", false).unwrap();

        let mut theirs = base.clone();
        theirs.notes = "Theirs".to_string();
        let theirs = bridge.update_task_checked(&base, &theirs).unwrap();
        let version = bridge.data_version().unwrap();

        let mut mine = base.clone();
        mine.title = "Renamed".to_string();
        mine.notes = "Mine".to_string();
        let conflict = bridge.update_task_checked(&base, &mine).unwrap_err();
        assert_eq!(conflict.kind, "conflict", "{conflict}");
        assert_eq!(conflict.id.as_deref(), Some(base.id.as_str()));
        assert_eq!(conflict.fields, vec!["notes"]);
        assert_eq!(conflict.current.as_deref(), Some(&theirs));
        assert_eq!(bridge.data_version().unwrap(), version);

        // Keep mine: apply the same edits to the reported task.
        let current = *conflict.current.unwrap();
        let mut keep_mine = current.clone();
        keep_mine.title = mine.title.clone();
        keep_mine.notes = mine.notes.clone();
        let saved = bridge.update_task_checked(&current, &keep_mine).unwrap();
        assert_eq!(saved.title, "Renamed");
        assert_eq!(saved.notes, "Mine");

        // Other errors carry no conflict context.
        let mut blank = saved.clone();
        blank.title = " ".to_string();
        let invalid = bridge.update_task_checked(&saved, &blank).unwrap_err();
        assert_eq!(invalid.kind, "invalid_input", "{invalid}");
        assert_eq!(invalid.id, None);
        assert!(invalid.fields.is_empty());
        assert_eq!(invalid.current, None);
    }

    #[test]
    fn update_task_from_preserves_unrelated_concurrent_edits() {
        let bridge = Bridge::open("").expect("open in-memory core");
        let project = bridge.create_project("Concurrent", None).unwrap();
        let lanes = bridge.lanes(&project.id).unwrap();
        let base = bridge.create_task(&lanes[1].id, "Initial", false).unwrap();

        // Concurrent edit updates notes.
        let mut notes_edit = base.clone();
        notes_edit.notes = "Saved concurrently".to_string();
        bridge.update_task_from(&base, &notes_edit).unwrap();

        // Editor holding `base` updates only title.
        let mut title_edit = base.clone();
        title_edit.title = "Renamed".to_string();
        let merged = bridge.update_task_from(&base, &title_edit).unwrap();
        assert_eq!(merged.title, "Renamed");
        assert_eq!(merged.notes, "Saved concurrently");
    }

    #[test]
    fn history_names_the_actor_and_restores_a_change() {
        let bridge = Bridge::open("").expect("open in-memory core");
        let project = bridge.create_project("History", None).unwrap();
        let lanes = bridge.lanes(&project.id).unwrap();
        let task = bridge.create_task(&lanes[1].id, "Ship", false).unwrap();
        bridge.set_actor("claude").unwrap();
        bridge.move_task(&task.id, &lanes[2].id, 0).unwrap();
        bridge.set_actor("").unwrap();
        bridge.move_task(&task.id, &lanes[3].id, 0).unwrap();

        let history = bridge.task_history(&task.id).unwrap();
        let shown: Vec<_> = history
            .iter()
            .map(|entry| {
                (
                    entry.change.as_str(),
                    entry.field.as_str(),
                    entry.old_value.as_str(),
                    entry.new_value.as_str(),
                    entry.actor.as_str(),
                    entry.restorable,
                )
            })
            .collect();
        assert_eq!(
            shown,
            vec![
                ("t3", "status", "In Progress", "Done", "", true),
                ("t2", "status", "To Do", "In Progress", "claude", true),
                ("t1", "created", "", "To Do", "", false),
            ]
        );
        assert_eq!(
            (history[0].item.as_str(), &history[0].item_id),
            ("task", &task.id)
        );

        bridge.restore_change("t2").unwrap();
        assert_eq!(
            bridge.tasks(&project.id).unwrap()[0].status,
            TaskStatus::Doing
        );
        let after = bridge.task_history(&task.id).unwrap();
        assert_eq!(after.len(), 4);
        assert_eq!(after[1..], history[..]);

        let version = bridge.data_version().unwrap();
        assert_eq!(
            bridge.restore_change("t1").unwrap_err().kind,
            "invalid_input"
        );
        assert_eq!(bridge.restore_change("t99").unwrap_err().kind, "not_found");
        assert_eq!(bridge.data_version().unwrap(), version);

        let changes = bridge.project_history(&project.id).unwrap();
        assert_eq!(changes.len(), 1);
        assert_eq!(
            (changes[0].change.as_str(), changes[0].item.as_str()),
            ("e1", "project")
        );
    }
}
