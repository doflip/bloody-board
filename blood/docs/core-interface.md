# Blood core interface and compatibility contract

Status: reviewed contract for BB-2; supervisor corrections incorporated.

## 1. Purpose and scope

This document defines the boundary between the Blood core in `blood/core` and the Linux
frontend in `blood/linux`. It is an interface contract, not an implementation of the core,
a storage engine, or a Linux UI.

The port target is OpenBoard's core and Linux frontend. Rattleboard is a semantic reference
for names, lanes, history, and agent ownership only. It is not the production target, and its
CLI, MCP server, proof system, and JSONL data store are not part of this contract.

The storage format is deliberately undecided. JSON is used below for bridge messages and
OpenBoard interchange only; it is not a decision to persist Blood data as JSON. Likewise, the
service contract does not depend on SQLite, JSONL, or any other physical representation; section 5.2
describes the adapter that BB-8 chose.

## 2. References and guiding rules

The implementation should use these references, in addition to the fork's `AGENTS.md` and
`CONTRIBUTING.md`:

- OpenBoard domain and rules: `core/src/model.rs`, `core/src/store.rs`, and `core/src/error.rs`.
- OpenBoard bridge and interchange: `core/src/ffi.rs` and `core/src/transfer.rs`.
- OpenBoard Linux integration: `linux/src/main.rs` and the existing Linux crate.
- OpenBoard fixtures: `samples/sample-data.json` and the import/export tests in
  `core/src/transfer.rs`.
- Blood language, ownership, effects, and FFI rules: the Blood checkout's
  `skills/blood/SKILL.md`, `docs/guide/language.md`, `docs/guide/ownership.md`,
  `docs/guide/effects.md`, and `docs/guide/ffi.md`, together with `docs/style.md` and
  `docs/invariants.md`.
- Rattleboard's documented command/MCP semantics, especially stable task ids, lane status,
  priorities and types, history, archive/restore, and claim ownership.

The core owns domain validation, invariants, and application operations. It does not own GTK
widgets, rendering, packaging, or a physical database schema. The Linux frontend owns GTK state
and calls the core through the bridge. Existing SQLite, Git, GTK, and packaging tools remain in
place; this contract does not replace or wrap them in a competing implementation.

Compatibility here means an external application/data/bridge contract. It is not a request to
preserve Blood's pre-1.0 compiler or internal APIs through deprecated compatibility layers. Any
temporary cutover adapter must have an explicit owner and removal criterion.

## 3. Core data types

The names below are logical Blood types and JSON field names. Codec derives and concrete Blood
declarations are implementation work; the semantics are normative.

### 3.1 Identity, scalar values, and errors

| Logical type | Blood representation | Contract |
| --- | --- | --- |
| `ProjectId`, `LaneId`, `TaskId`, `LabelId`, `ModuleId`, `ChangeId` | opaque `str` | Stable persistent identity. Callers must not parse or rewrite these values. |
| `ProjectKey` | validated `str` | 1–5 ASCII letters/digits, starts with a letter, normalized to uppercase. |
| `TaskNumber` | positive `i64` | Per-project sequence number; never reused during ordinary create/delete operations. Replace-import rebuilds project rows and counters like OpenBoard; merge imports preserve existing counters and allocate above existing numbers. |
| `DisplayTaskId` | `str` | `ProjectKey-TaskNumber`, such as `BB-2`; a display/lookup form, not a replacement for opaque `TaskId`. |
| `Timestamp` | `i64` | Milliseconds since the Unix epoch, matching OpenBoard's timestamps. |
| `CalendarDate` | validated `str` | `YYYY-MM-DD`, with no time zone. |
| `Markdown` | `str` | Opaque notes text in the core; rendering belongs to the frontend. |
| `JsonValue` | Blood JSON value | Only for versioned raw history/extension data and bridge messages, not a storage format. |

A missing entity is `.None` (`Option<T>`), not an empty record or a sentinel id. Fallible core
operations declare `fails { Error }`. `Error` has a stable `kind` and a human-readable `message`;
optional `id`/`field` context may be included. A checked save refused over competing edits adds
`conflict { fields, current }`: the wire names of all conflicting fields and the task as stored
(section 4.3). Errors must not contain claim keys or other secrets.

The bridge error kinds are:

| Kind | Meaning |
| --- | --- |
| `invalid_input` | Validation failure, illegal state, malformed domain input, or a refused claim. |
| `not_found` | A requested entity or change does not exist. |
| `storage` | An adapter read, write, lock, encoding, or recovery failure. |
| `import` | OpenBoard JSON validation, unsupported version, or import failure. |
| `bad_call` | Unknown bridge method, malformed arguments, invalid handle, or ABI misuse. |
| `conflict` | An optimistic version/transaction conflict; claim refusal remains `invalid_input` for OpenBoard compatibility. |
| `unsupported` | A valid operation is not provided by the selected core/adapter. |
| `panic` | An internal failure contained at the FFI boundary; it must never escape as undefined behavior. |

### 3.2 Closed enumerations

Wire values are lowercase strings. Frontend display labels are presentation concerns.

| Type | Variants and wire values | Important rule |
| --- | --- | --- |
| `TaskStatus` | `Backlog`/`backlog`, `Todo`/`todo`, `Doing`/`doing`, `Done`/`done` | A task's status is derived from its lane. |
| `Priority` | `NoPriority`/`none`, `Low`/`low`, `Medium`/`medium`, `High`/`high`, `Urgent`/`urgent` | Old OpenBoard input may use `normal` as an alias for `none`; new output uses `none`. |
| `TaskKind` | `Task`/`task`, `Bug`/`bug`, `Feature`/`feature`, `Improvement`/`improvement` | Stable task type. |
| `ThemeMode` | `Auto`/`auto`, `Light`/`light`, `Dark`/`dark` | Data only; the core does not choose GTK appearance. |
| `LinkKind` | `Blocks`/`blocks`, `Relates`/`relates`, `Evidence`/`evidence` | What a link says about its two ends. |
| `AgentSession` | empty/`""`, `Working`/`working`, `Blocked`/`blocked`, `Idle`/`idle` | Only working and blocked hold a task. |

### 3.3 Records

#### Project

| Field | Type | Contract |
| --- | --- | --- |
| `id` | `ProjectId` | Stable opaque identity. |
| `name` | `str` | Required, trimmed, non-empty. |
| `key` | `ProjectKey` | Unique among projects; suggested from the name when omitted. |
| `notes` | `Markdown` | Defaults to empty. |
| `archived` | `bool` | Archived projects are omitted from ordinary lists unless requested. |
| `sort_order` | `i64` | Active-project sidebar order; archived projects retain their place after active projects. |
| `created_at` | `Timestamp` | Creation time. |
| `icon`, `color` | `str` | Presentation metadata; empty icon means no icon. |
| `theme_colors` | `Vec<str>` | At most three normalized `#RRGGBB` values. |
| `theme_mode` | `ThemeMode` | Defaults to `auto`. |
| `theme_intensity`, `theme_grain` | `i64` | Clamped to 0–100; defaults are 50 and 0 respectively. |

`NewProject` contains the editable creation fields (`name`, optional `key`, `icon`, `color`, and
theme fields). Creating a project also creates the default Backlog, To Do, In Progress, and Done
lanes atomically.

#### Lane

| Field | Type | Contract |
| --- | --- | --- |
| `id` | `LaneId` | Stable opaque identity. |
| `project_id` | `ProjectId` | Owning project. |
| `name` | `str` | Required, trimmed, non-empty; names need not be unique across statuses. |
| `status` | `TaskStatus` | Backlog is singular and immutable; other lanes may share To Do, In Progress, or Done. |
| `sort_order` | `i64` | Backlog first, then board order. |

A project has exactly one Backlog lane. It cannot be created, deleted, or retyped. Board lanes
are ordered independently of the backlog.

#### Label

| Field | Type | Contract |
| --- | --- | --- |
| `id` | `LabelId` | Stable opaque identity. |
| `project_id` | `ProjectId` | Owning project. |
| `name` | `str` | Required, trimmed, non-empty. |
| `color` | `str` | A palette token; the core validates the token, while GTK chooses its rendering. |
| `sort_order` | `i64` | Project label order. |

A task's `label_ids` is a set-like list: duplicates are removed, and every label must belong to
the task's project. Changing a label's name does not change task identity.

#### Module

| Field | Type | Contract |
| --- | --- | --- |
| `id` | `ModuleId` | Stable opaque identity. |
| `project_id` | `ProjectId` | Owning project. |
| `name` | `str` | Required, trimmed, non-empty. |
| `description` | `Markdown` | Defaults to empty and is trimmed at the boundary. |
| `sort_order` | `i64` | Project module order. |
| `archived` | `bool` | Archiving preserves task assignments and history. |

A task may have at most one `module_id`, and that module must belong to the same project.
Deleting a module leaves its tasks unassigned; archiving does not.

#### Task (work item)

| Field | Type | Contract |
| --- | --- | --- |
| `id` | `TaskId` | Stable opaque identity. |
| `project_id` | `ProjectId` | Owning project. |
| `lane_id` | `LaneId` | Current lane in the same project. |
| `number` | `TaskNumber` | Per-project, never reused; supplies the display id with the project key. |
| `title` | `str` | Required, trimmed, non-empty. |
| `notes` | `Markdown` | Defaults to empty. |
| `status` | `TaskStatus` | Always the current lane's status. |
| `priority` | `Priority` | Defaults to `none`. |
| `due_date` | `Option<CalendarDate>` | `None` when absent; no time zone. |
| `sort_order` | `i64` | Order within the lane. |
| `created_at` | `Timestamp` | Creation time. |
| `completed_at` | `Option<Timestamp>` | Set on entry to Done, cleared on exit; not tied to Git commit metadata. |
| `label_ids` | `Vec<LabelId>` | Same-project labels, without duplicates. |
| `kind` | `TaskKind` | Defaults to `task`. |
| `module_id` | `Option<ModuleId>` | Optional same-project module. |
| `archived_at` | `Option<Timestamp>` | Hidden from ordinary board/list/search results while set; history remains. |
| `agent` | `str` | Last/normalized agent name; empty when never claimed. |
| `agent_session` | `AgentSession` | Ownership state, managed only by claim operations. |

`commit_id` is the full id of a Git commit and `commit_date` is Git's ISO 8601 committer timestamp
with its offset; a task has both or neither (section 4.6). Neither is a task-completion timestamp.
`cycle_id` is a reserved compatibility field for a later OpenBoard feature and has no behavior yet.

The claim key is internal ownership state, not a public `Task` field. It must never appear in
task JSON, history, OpenBoard exports, errors, logs, or GTK state. Only the Blood operation
`claim_task` returns it (section 4.4).

#### Link

| Field | Type | Contract |
| --- | --- | --- |
| `id` | `str` | Stable opaque identity; not used again after the link is removed. |
| `source_item` | `TaskId` | The task the link starts from. |
| `kind` | `LinkKind` | `blocks`, `relates` or `evidence`. |
| `target_item` | `Option<TaskId>` | The other task of `blocks` and `relates`, in any project; `None` for `evidence`. |
| `target_ref` | `Option<str>` | A URL or file path, trimmed and non-empty, for `evidence`; `None` for the other kinds. The core neither checks nor opens it, and other programs write it too. |
| `created_at` | `Timestamp` | Creation time. |

The source of a `blocks` link blocks its target. A link is made and removed, never edited. Archiving a
task or its project leaves its links; a task that is gone for good takes them along.

#### History and change records

History records what changed, who changed it, and when. Every core mutation adds entries for what
it changed, indirect changes included (a deleted lane moving its tasks). A changed position is not
recorded. Entries are not part of `Snapshot`; they are read by query (section 4.4). A `Change` is:

| Field | Type | Contract |
| --- | --- | --- |
| `change` | `ChangeId` | `t<seq>` for a task's entry, `e<seq>` for any other; `seq` is store-local. The argument of `restore_change` and `undo_change`. |
| `item` | `str` | `task`, `project`, `lane`, `label`, `module`, `cycle`, or `link`; OpenBoard also writes other kinds. |
| `item_id` | `str` | Id of that item. |
| `at` | `Timestamp` | Change time. |
| `field` | `str` | Stable field/event name (below). |
| `old_value`, `new_value` | `str` | Human-readable before/after values, retained even if a named entity is later renamed. |
| `actor` | `str` | Who made the change (`set_actor`); empty for the person using the app. |
| `outcome` | `str` | Empty, or `applied`, `older`, `refused`, or `renumbered` for imported/remote changes. |
| `reason` | `str` | Empty for every entry this core writes; kept as stored otherwise. |
| `restorable` | `bool` | Whether `restore_change` would succeed now. |
| `undoable` | `bool` | Whether `undo_change` would succeed now. |

A task's fields are `created` (`new_value` is the lane name), `title`, `notes`, `type`,
`priority`, `due date`, `module`, `labels`, `status`, `links`, `archived`, and `restored`. `status` shows
lane names, `type` and `priority` show display names (such as `No priority`), and `labels` shows
the sorted label names joined with `, `. Deleting a label or module adds no entry to its tasks.
`links` is an entry of the link's source task only: the new value of a new link, or the old value of a
removed one, is its kind and the target's display id (`blocks WEB-2`) or its text
(`evidence https://example.com`).

Projects, lanes, labels, and modules record `created` and `deleted` (the name is the new or old
value), `archived` and `restored`, and one entry per edited field under its export name, such as
`name` or `color`. What is created or goes together with its project has no entry of its own. A
deleted item's entry keeps a copy of the record. A removed link has a `deleted` entry too, in the
project of its source task, with the kind as the old value; a new link has none. Unlike this core,
OpenBoard's local edits record only the deletions of these items; it can read and restore the other
entries.

A `title` or `notes` edit extends the task's latest entry, instead of adding one, when that entry
has the same field and actor, no outcome, and is less than 60 seconds old; an edit back to where
that entry began removes it. Otherwise entries are only added, except that a task takes its
history with it when it is removed and an import replaces history (section 7.2). Raw before/after
values are kept for restoring after renames; they are not in `Change` or in OpenBoard JSON.

## 4. Core operations

All operations use the neutral domain records above. Unless stated otherwise, a successful
mutation returns the saved record (or the updated collection) and a failed mutation writes
nothing. Core functions may declare `needs { Storage }`; the application or test root supplies
the adapter with `provide`. No operation takes a GTK object or opens a database itself.

### 4.1 Store and projects

| Operation | Required behavior |
| --- | --- |
| `data_version() -> u64` | Monotonic local version for refresh/polling; it is not a persistent format version. |
| `projects(include_archived: bool) -> Vec<Project>` | Active projects in sidebar order; include archived only on request. |
| `project(id: ProjectId) -> Option<Project>` | Find active or archived project by opaque id. |
| `suggest_project_key(name: str) -> ProjectKey` | Preview a unique key without creating a project. |
| `create_project(draft: NewProject) -> Project` | Validate, allocate identity/key/order, and create default lanes atomically. |
| `update_project(project: Project) -> Project` | Save editable project fields; preserve identity and creation metadata. |
| `rename_project(id: ProjectId, name: str) -> Project` | Convenience for the name-only edit. |
| `move_project(id: ProjectId, index: u32) -> Vec<Project>` | Reorder active projects; index is counted after removing the project and is clamped to the end. |
| `set_project_archived(id: ProjectId, archived: bool) -> Project` | Hide/show without deleting data. |
| `delete_project(id: ProjectId)` | Explicit hard delete only; not an agent default and not part of the initial GTK surface. Dependent cleanup is atomic at the adapter boundary. |

### 4.2 Lanes

| Operation | Required behavior |
| --- | --- |
| `lanes(project_id: ProjectId) -> Vec<Lane>` | Backlog first, then board order. |
| `create_lane(project_id: ProjectId, name: str, status: TaskStatus) -> Lane` | Reject Backlog; place non-Done lanes before the first Done lane and Done lanes at the end. |
| `rename_lane(id: LaneId, name: str) -> Lane` | Rename without changing task status or identity. |
| `set_lane_status(id: LaneId, status: TaskStatus) -> Lane` | Retype a non-Backlog lane and update every contained task and completion/claim state atomically. |
| `move_lane(id: LaneId, index: u32) -> Vec<Lane>` | Reorder board lanes; the backlog is not counted. |
| `delete_lane(id: LaneId, move_tasks_to: LaneId)` | Move all tasks to another lane in the same project, then delete; Backlog and self-target are invalid. |

### 4.3 Tasks, labels, and modules

| Area | Operations and semantics |
| --- | --- |
| Query | `tasks(project_id) -> Vec<Task>` in lane order; `task(id) -> Option<Task>` including archived; `archived_tasks(project_id) -> Vec<Task>` newest archived first. |
| Create | `create_task(lane_id, title, at_top: bool) -> Task`: allocate the next project number, inherit the lane status, and insert at the requested end of the lane. |
| Edit | `update_task(task) -> Task` for full editable-record saves; `update_task_from(base, edited) -> Task` applies only fields changed from `base` to the current stored task, preserving unrelated concurrent edits; `update_task_checked(base, edited) -> Task` does the same but refuses to overwrite a competing edit (below). |
| Move | `move_task(id, lane_id, index) -> Task`: atomically change lane/order and derive status; `set_task_status(id, status)` moves to the first lane with that status or fails if none exists. |
| Labels | `labels(project_id)`, `create_label`, `update_label`, `delete_label`, and `set_task_labels(task_id, label_ids)`. Deleting a label removes its assignments but retains history. |
| Modules | `modules(project_id)`, `create_module`, `update_module`, `set_module_archived`, and `delete_module`. Deleting a module leaves tasks unassigned. |
| Archive | `archive_task(id)` hides rather than deletes, ends any live claim, removes sidebar pins when pins are implemented, and retains history; `restore_task(id)` returns it to its previous lane. |
| Hard delete | `delete_task(id)` is reserved for explicit OpenBoard parity and is not exposed to agents or the initial Linux UI. Archive is the normal operation. |

`update_task_checked` checks `title`, `notes`, `priority`, `due_date`, `label_ids`, `kind`, `module_id`,
and `commit_id`, comparing expected values inside the writing transaction; there is no task revision.
A field conflicts when both the caller and the store changed it from `base`, to different values.
Titles are compared trimmed and label ids as a set, ignoring order and duplicates. If any field
conflicts, nothing is written and the error is `conflict` with `id`, every conflicting field in the
order above, and the current task. Validation, not-found, immutable-field, and unsupported-field
errors take precedence, also those of Git. `agent` and `agent_session` are ignored by all three operations, as in
OpenBoard: a save never changes a claim, not even one made after the copy was read. As with `update_task_from`, a lane move or archive made after `base` was
read is kept and the edit applies to the moved or archived task.

A lost commit race is rechecked on a fresh snapshot, up to three attempts in all; after that the
error is `conflict` without field context, and nothing was written. To keep the caller's values
after a field conflict, send `current` as the new `base`, and as `edited` a copy of `current` with
all of the caller's own changes applied again (not only the conflicting ones). The retry is checked
in the same way.

A move into Done stamps `completed_at`; a move out of Done clears it. A task cannot be moved
between projects. All label/module/lane references are checked in the same transaction as the
mutation. Agent/name-based convenience lookup is a separate adapter concern; the GTK bridge uses
opaque ids.

#### Links

| Operation | Contract |
| --- | --- |
| `item_links(task_id: Option<TaskId>) -> Vec<Link>` | The links with this task at either end, or all links, by `created_at` and then id. An unknown task has none. |
| `create_item_link(source_item, kind, target_item?, target_ref?) -> Link` | Link two tasks, or a task to its evidence. |
| `delete_item_link(id)` | Remove a link; `not_found` if it is gone. |
| `blocked_task_ids(project_id: Option<ProjectId>) -> Vec<TaskId>` | The open tasks, of one project or of all, that at least one open task blocks. Open is neither done nor archived. Each id comes once, in no promised order. The blocker can be in another project, also an archived one. |

`create_item_link` checks everything inside its writing transaction, so two programs that link at the
same moment can't make a copy or a loop. It refuses, with OpenBoard's messages:

- `not_found`: the source or the target task is not there. Archived and done tasks can be linked.
- `invalid_input`: a task linked to itself; a target that doesn't fit the kind, or none; a link that
  exists already (`relates` is the same in both directions; evidence is the same if its text is); and a
  `blocks` link whose target already blocks its source, directly or through any number of tasks in any
  project.

### 4.4 History, restoration, and claims

| Operation | Contract |
| --- | --- |
| `set_actor(actor)` | Record this trimmed name on later changes made through the same open store; empty is the local user. |
| `task_history(task_id) -> Vec<Change>` | Task history, newest first; archived tasks retain it. An unknown id has none. |
| `project_history(project_id) -> Vec<Change>` | History of the project and its lanes, labels, modules, and cycles (and removed tasks and links), newest first. |
| `restore_change(change: ChangeId)` | Make the value the entry set the value again, or bring back what it deleted, as a new edit; a failure writes nothing. |
| `undo_change(change: ChangeId)` | Make the value the entry replaced the value again, as a new edit; a failure writes nothing. Not in OpenBoard. |
| `claim_task(id, agent, claim?, force) -> ClaimResult` | Give the task to an agent, move it to the top of the first In Progress lane unless it is in one, and return the key of the claim. |
| `release_task(id, agent?, claim?) -> Task` | End the claim: the task stays in its lane, the agent's name stays, and the session is idle. Releasing a task that nobody holds changes nothing. |
| `set_agent_session(id, session, agent?, claim?) -> Task` | Change a held task between working and blocked. |

Restoring sets the entry's `new_value`, as in OpenBoard; undoing sets its `old_value`, whatever
happened since. Only undoing reaches the value a task began with, because no entry set that one. It
works for a task's `title`, `notes`, `type`, `priority`, `due date`, `commit ID`, `module`, `labels`, and
`status` entries, except those with the outcome `older` or `refused`, which never took effect;
anything else is `invalid_input`. What follows holds for both.

The old entries stay and the edit gets its own: a restored `title` or `notes` never extends or
removes the latest entry, as it can in OpenBoard. It passes the usual validation. In addition:

- A value that is already current succeeds and records nothing. A `status` restore puts the task
  at the top of that lane, even if it is in it already.
- Lanes and modules are found by id, or by name for entries without raw values (imported ones).
  A `labels` restore sets those of the entry's labels that still exist.
- A `deleted` entry brings back a lane, label, module, or cycle, but not the assignments tasks had
  to it. A lane keeps its old `sort_order`; a tie with another lane is broken by id (OpenBoard
  leaves it open). A project or task that is gone cannot come back.
- The `deleted` entry of a link brings it back with its id and time, if a new link would be allowed: both
  tasks are there and it makes no copy or loop. Its source task gets a `links` entry like for any new
  link; OpenBoard brings the link back without one. A task's own `links` entries can be neither
  restored nor undone, as in OpenBoard.
- Errors: a `change` that is not `t<seq>` or `e<seq>` is `invalid_input`, and one with no entry is
  `not_found`. A target that is gone (or, for `deleted`, already here) and an entry with nothing to
  restore, such as `created`, `agent`, or `commit date`, are `invalid_input`. A task's `cycle` entries and
  other kinds of item are `unsupported`.
- A `commit ID` is looked up again like any other change of it (section 4.6), and its time comes with it.
  Unlinking needs no Git. `restorable` and `undoable` don't ask Git: they are true if the project has a
  repository to look in, and the call can still fail if the commit is not there.

Claims (BB-10, `claims.blood`) work as in OpenBoard, with its messages. Each operation checks and
changes the claim in one transaction that holds the store's write lock from before its read, so two
programs that claim at the same moment can't both get the task.

- An agent name is trimmed, put in lower case, and has 1 to 32 letters, digits, `.`, `-`, or `_`. A
  key has 1 to 64 of these characters, and its letters keep their case. Anything else is `invalid_input`.
- `claim_task` is refused for a task that is archived or done, for one whose project has no In Progress
  lane, and while another agent holds it. Two sessions with the same name are told apart by their keys.
  `force` takes the task over, with a new key.
- `claim` is the key of a claim to go on with, or the key that a new claim gets. Without it the new
  claim gets a random UUID from the operating system's source.
- `release_task` and `set_agent_session` check what they are given: `agent` must be the one that holds
  the task, and `claim` its key. A person releases without a key.
- A claim from before there were keys has none, and every session of the same agent can go on with it.
- A claim ends when its task gets done or archived, whatever does it: a move, a status, an archive, a lane
  that is retyped or deleted, a restored or undone change, or an import. The name stays, the session is
  empty, and the key is deleted. Moving between open lanes keeps the claim.
- Each change that can be seen adds an `agent` entry such as `codex · Working` to the history: before the
  `status` entry when an agent claims, after it when a task gets done, and before `archived`. These
  entries can be neither restored nor undone. A new key alone adds none.
- A claim in an imported file becomes idle, and a claim that is live in the store keeps its key. Exports
  have no keys.

`ClaimResult` has the saved `task` and the `claim`, which is empty for a claim without a key that went on
unchanged. Over the C ABI `claim_task` returns the task alone, as OpenBoard's does (section 6.2). A
program that claims over the C ABI therefore makes its own key, from a cryptographically sound source of
random numbers, and passes it as `claim`: if the call succeeds, that is the key, except that a claim that
goes on unchanged keeps the one it had. No Rattleboard CLI/MCP protocol is implied by these core operations.

### 4.5 Search

| Operation | Contract |
| --- | --- |
| `search(query, limit: u32) -> SearchResults` | The `projects`, `tasks`, and `modules` that match, across all active projects. `limit` is for the tasks; there are never more than 8 projects and 8 modules. |
| `search_tasks(query, limit: u32) -> Vec<Task>` | Only the tasks of `search`. |

The query is split into words at white space, and a query without words finds nothing. Every word must
be somewhere in an item; order and case don't matter, also beyond ASCII. Archived projects, all that is
in them, and archived tasks are left out; archived modules are not.

- A **project** matches by its name, key, and notes. Projects are in sidebar order.
- A **module** matches by its name and description. Words may be in its project's name or key instead,
  but not all of them. Modules are in the order of their projects, then in their own.
- A **task** gets points for each word, for the first of these that fits: the word is its id (100), or
  the start of its id and has a dash (80); the title begins with it (40), a word in the title does (30),
  or it is elsewhere in the title (20); it is in a label (12), the module's name (10), the notes (6), or
  the project's name or key (1). A task that only its project's name and key match is left out. A task
  that is not done gets 5 more. The highest sum comes first, then the newest task, then the highest
  number.

Each search is one consistent read of the store. There is no index, so a result is never older than the
call.

This is OpenBoard's search, with two differences. OpenBoard also matches the names of attached files (8
points); there are no attachments here yet. And the two small forms of the Greek sigma (`σ`, `ς`) count
as one letter: Blood's `std` has no lower case that depends on the place in a word, so OpenBoard's rule
can't be followed. This finds all that OpenBoard finds, and also a word typed with the other form.

### 4.6 Git repositories and commits

| Operation | Contract |
| --- | --- |
| `project_repository(project_id) -> Option<str>` | The top folder of the project's local working tree. |
| `set_project_repository(project_id, path?)` | Link the project to the working tree that `path` is in; an empty path or none unlinks it. Tasks keep their commits. No history entry. |
| `commit_details(project_id, id) -> CommitDetails` | What Git says about a commit: `id`, `repository`, `text` (`git show --stat`), and `github_url` if the remote `origin` is on GitHub. |
| `set_task_commit(task, commit_id?) -> Task` | `update_task_from` with only the commit changed. |
| `update_task_preserving_commit(task) -> Task` | `update_task` that leaves the commit alone. |

`update_task`, `update_task_from`, and `update_task_checked` take a changed `commit_id` too. It is 4 to 64
hex digits that name one commit in the project's repository, and is saved as the full id with Git's time.
Empty or null clears both. `commit_date` can't be changed by itself (`invalid_input`). A commit that stays
the same needs neither the repository nor Git. The changes are the history entries `commit ID` and
`commit date`. What Git refuses is `invalid_input`, and its message never has the path in it.

The repository path belongs to this computer: it is in the data file, but never in an export, a history
entry, an error, or an import. A `Replace` import removes it, as in OpenBoard, and `Merge` keeps it.

Git (`git.blood`) is the installed `git`, started without a shell, a pager, replaced objects, hooks, or
any `GIT_*` variable of the environment. In addition to OpenBoard's protections:

- Git runs while no transaction is open. An operation that needs a commit fails with the question, Git is
  asked, and the operation runs again. If the project's repository has changed meanwhile, Git is asked
  anew, up to three times in all; then it is `conflict`. OpenBoard holds the write lock while Git runs.
- A command that takes longer than 10 seconds is stopped with all that it started.
- Nothing is fetched: `GIT_NO_LAZY_FETCH=1` and no allowed protocol. In a partial clone a commit whose
  parts are missing can be linked but may have no details.
- Newer versions of Git write UTC as `Z`. It is saved as `+00:00`. OpenBoard refuses those commits.
- The text of `commit_details` ends after 256 KiB, with a line that says so. A path or an answer that is
  not UTF-8 is an error.
- A folder without a working tree has its own message. OpenBoard has the one about commits there too.
- If someone else has linked the same commit already, linking it changes nothing. OpenBoard says then that
  timestamps are read-only.

A program that must not start others provides `Git.Absent`: what needs Git is `unsupported` there. The
browser trial does.

## 5. Storage-adapter boundary

### 5.1 Neutral contract

Persistence is a Blood service/layer, not a core dependency on a file format. The adapter must
provide the following logical operations (the exact Blood service declarations are follow-up
implementation work):

| Adapter operation | Required semantics |
| --- | --- |
| `open(location)` | Open an adapter-specific location and return an opaque handle. Core does not interpret the location. |
| `read(handle)` | Return one consistent, format-neutral snapshot of the domain records and local metadata. |
| `history(handle, query)` | Return the queried history entries and the snapshot of the same moment. Inside this session's transaction it does not see uncommitted changes. |
| `set_actor(handle, actor)` | Set the actor of the transactions that begin later in this session. |
| `begin(handle)` | Start a transaction in which a core mutation can read and write neutral records; it carries the actor and the history steps to apply. |
| `commit(move transaction)` | Atomically commit all changes, history included, and return the new local `data_version`; failure rolls back the whole mutation. |
| `rollback(move transaction)` | Discard an uncommitted transaction without changing the visible snapshot. |
| `data_version(handle)` | Return the current local version for change detection. |
| `close(move handle)` | Release the handle exactly once; pending work is finished or rolled back according to adapter rules. |

An adapter may implement these operations with records, snapshots, SQL, files, or another
mechanism internally. It must not expose SQL statements, SQLite connections, JSONL rows, or
GTK types to core domain code. Core may use Blood JSON for transport/interchange, but must not
make a JSON file its implicit persistent store.

Every adapter must provide:

1. Atomic multi-record mutations and rollback on validation or I/O failure.
2. A lock or optimistic-version check preventing two writers from losing each other's changes.
3. A consistent snapshot and monotonic local version for Linux refresh.
4. Stable ids, ordering, history, and claim state across reopen when persistence is enabled.
5. Adapter-owned crash recovery and migration behavior.

The in-memory adapter (BB-4) and the data file adapter (BB-8) run the same domain and compatibility
tests.

### 5.2 The data file (BB-8)

`blood/core/sqlite_store.blood` keeps the board in one SQLite file, through Blood's `bsqlite`
package. An empty location opens a store in memory; any other is the path of the data file, created
with its folder if missing and readable only by its owner.

- **Format.** The file has OpenBoard's schema 24, so OpenBoard can open and edit it. Its `pin_by_item`
  index is replaced by three partial indexes with the same effect, because `bsqlite` cannot write to a
  database with an index on an expression. The table `bloody_board_store` marks the file as ours. Its
  one row holds the format number (1), the data version, the id counters and the latest commit
  tokens. A later format is a step inside one transaction at open.
- **Refused, and left unchanged:** OpenBoard's own files (move the data with a JSON import), other
  databases, files that are not databases or are damaged, a newer format, and any `user_version` other
  than 24. The last also holds while the file is open: a newer OpenBoard that opens our file upgrades
  it, and Bloody Board then refuses it until it supports that schema.
- **Writing.** `begin` takes SQLite's write lock and holds it to the end of the transaction. A lock
  held elsewhere is waited for up to 5 seconds, then reported as a `Storage` error. `commit` writes
  only the rows that differ, by primary key, so columns and tables that `Snapshot` has no field for
  keep their data. The order of a task's labels is not kept as such: a new order alone is no change.
- **History.** Entries are written in the same transaction and commit as the change they describe:
  task entries in `task_change`, all others in `entity_change`. Their `device`, `clock`, and `origin`
  columns are left empty. The tables `change_feed` and `field_clock` are not written, and `device`
  only gets its id when the file is created.
- **Crash safety.** A write-ahead log, synced at every commit. When COMMIT fails, the adapter reopens
  the file and looks for the commit's token. It reports the change as saved, as not saved, or, if the
  file cannot be read, as unconfirmed. It never repeats a write.
- **`data_version`** rises with every commit to the file by any program. The number belongs to the
  open store: compare it only with earlier values from the same handle.

`Snapshot.cycles` holds imported cycles only so that a task's `cycle_id` has a row to refer to. There
are no cycle operations, and a store export still has no cycles.

## 6. Linux bridge contract

### 6.1 Existing skeleton and C surface

The existing `blood/core/core.blood` exports `bloody_board_core_abi_version()` with ABI value 1,
and `blood/linux/src/main.rs` links `libbloody_board_core`. That symbol and its meaning remain
unchanged by this document. The Linux GTK application remains the frontend; the bridge replaces
only the standalone stub when BB-6 connects it to the real core.

The initial logical C surface is:

```c
/* BloodStore is opaque to callers. */
uint32_t bloody_board_core_abi_version(void);
BloodStore *bloody_board_core_open(const char *location, char **error);
void bloody_board_core_close(BloodStore *store);
char *bloody_board_core_call(const BloodStore *store,
                             const char *method,
                             const char *arguments_json);
void bloody_board_core_string_free(char *text);
```

The Blood declarations must use the documented `@export`, `@repr(C)`, pointer, and Ffi manifest
rules. In particular:

- No Blood slice return is allowed. Strings/buffers crossing the boundary have explicit ownership
  and a matching free operation; returned strings are freed once with
  `bloody_board_core_string_free`.
- `location` is empty for a store in memory, or the path of a data file (section 5.2). The core does
  not choose a default location. The GTK app opens `$BLOODY_BOARD_STORE`, or else
  `bloody-board/store.db` in the user's data folder (`$XDG_DATA_HOME`, `~/.local/share`).
- `open` returns null on failure and, when `error` is non-null, supplies an owned error string.
  `call` always returns an owned JSON string, including for errors. Null close is a no-op; a live
  handle must be closed once.
- Null pointers, invalid UTF-8, malformed JSON, unknown methods, and invalid handles produce
  errors, never undefined behavior. Blood traps are contained and checked on the same thread
  using the runtime trap facilities described by the Blood FFI guide. No panic crosses the C
  boundary.
- Every new C symbol must be covered by the package's Ffi symbol declaration. The existing
  `bloody_board_core_*` prefix does not implicitly authorize unrelated runtime symbols.
- Blood source remains free of `unsafe` blocks. The Rust Linux side may declare and call the C
  symbols as it already does; it remains responsible for GTK and C memory safety.

### 6.2 JSON call protocol

`method` is a UTF-8 core operation name. `arguments_json` is null or a JSON object whose fields
use the snake_case names in the records and operation tables. A successful call returns:

```json
{"ok": <JSON value>}
```

A failed call returns:

```json
{"error": {"kind": "invalid_input", "message": "..."}}
```

The kind is one of the stable values in section 3.1. Unknown methods and malformed bridge calls
are `bad_call`; they must not silently fall back to another implementation. Domain records use
the field names and lowercase enum values above. Optional arguments may be omitted or null where
the operation documentation permits it.

The history methods are:

| Method | Arguments | `ok` value | Errors |
| --- | --- | --- | --- |
| `set_actor` | `{"actor": str}` | `null` | |
| `task_history` | `{"task_id": str}` | array of `Change`, newest first | |
| `project_history` | `{"project_id": str}` | array of `Change`, newest first | |
| `restore_change` | `{"change": str}` | `null` | `invalid_input`, `not_found`, `unsupported` (section 4.4) |
| `undo_change` | `{"change": str}` | `null` | as for `restore_change` |

A missing argument is `bad_call`, and any of them can report `storage`. A `Change` object has every
field of section 3.3: `at` is a number, `restorable` a boolean, and the rest are strings.

The search methods (section 4.5) are:

| Method | Arguments | `ok` value | Errors |
| --- | --- | --- | --- |
| `search` | `{"query": str, "limit": u32}` | `{"projects": [Project], "tasks": [Task], "modules": [Module]}` with full records | |
| `search_tasks` | `{"query": str, "limit": u32}` | the array of `Task` that `search` has in `tasks` | |

Both arguments are required. One that is missing, or a `limit` that is no `u32`, is `bad_call`; a data
file that can't be read is `storage`. A query that finds nothing is no error.

The link methods (section 4.3) are:

| Method | Arguments | `ok` value | Errors |
| --- | --- | --- | --- |
| `item_links` | `{"task_id": str or null}` | array of `Link`, oldest first | |
| `create_item_link` | `{"source_item": str, "kind": str, "target_item": str or null, "target_ref": str or null}` | the `Link` | `invalid_input`, `not_found` |
| `delete_item_link` | `{"id": str}` | `null` | `not_found` |
| `blocked_task_ids` | `{"project_id": str or null}` | array of task ids | |

Names, arguments, and results are those of OpenBoard's bridge. Every argument is required, also a null
one. A missing argument or an unknown `kind` is `bad_call`.

`update_task_checked` takes the same arguments as `update_task_from` (`base`, `task`). Only its
field conflict adds members to the error object; every other error has just `kind` and `message`:

```json
{"error": {"kind": "conflict", "message": "...", "id": "task-1", "fields": ["title"], "current": {"...": "full task record"}}}
```

The claim methods (section 4.4) are:

| Method | Arguments | `ok` value | Errors |
| --- | --- | --- | --- |
| `claim_task` | `{"id": str, "agent": str, "claim"?: str or null, "force"?: bool or null}` | the `Task`, without the key | `invalid_input`, `not_found` |
| `release_task` | `{"id": str, "agent"?: str or null, "claim"?: str or null}` | the `Task` | `invalid_input`, `not_found` |
| `set_agent_session` | `{"id": str, "session": str, "agent"?: str or null, "claim"?: str or null}` | the `Task` | `invalid_input`, `not_found` |

A missing `id`, `agent` of `claim_task`, or `session`, and an unknown `session` are `bad_call`. The GTK app
only calls `release_task`, with the agent that it shows, so that a claim that another agent has made
meanwhile stays. It never claims.

The Git methods (section 4.6) are:

| Method | Arguments | `ok` value | Errors |
| --- | --- | --- | --- |
| `project_repository` | `{"project_id": str}` | the path, or an empty text | `not_found` |
| `set_project_repository` | `{"project_id": str, "path": str or null}` | `null` | `invalid_input`, `not_found` |
| `commit_details` | `{"project_id": str, "id": str}` | `{"id", "repository", "text": str, "github_url": str or null}` | `invalid_input`, `not_found` |
| `set_task_commit` | `{"task": Task, "commit_id": str or null}` | the `Task` | as for `update_task_from` |
| `update_task_preserving_commit` | `{"task": Task}` | the `Task` | as for `update_task` |

Every argument is required, also a null one. `update_task` with a `task` that has no member `commit_id`
keeps the commit, as in OpenBoard; null clears it. A call that asks Git can take 10 seconds or more, so it
never belongs on a thread that draws.

The GTK method set covers projects, lanes, tasks, labels, modules, history/restoration, search,
links/evidence, releasing claims, repositories and commits, and `data_version`. Hard deletes,
cycles/pins/attachments, connectors, and import/export execution are not GTK methods yet. They remain
separate follow-up interfaces.

### 6.3 Lifecycle, threading, and versioning

- The Linux side checks `bloody_board_core_abi_version()` before making other calls. An
  unsupported version is reported rather than guessed at.
- Calls are synchronous and may come from any thread. The app never makes one on the GTK main
  thread, because a call can wait up to 5 seconds for another program's lock. Two worker threads
  (`linux/src/worker.rs`) each open their own store handle, do their jobs in order and close it. One
  only reads, the other one writes, so the board and the history can be read while a change waits.
  A trap is reported by the thread that made the call, so the call and `blood_last_trap_msg` stay
  together there.
- The main thread hands over a job, which is a whole refresh or a whole save with its check, and
  gets the answer as a future on its main loop. No GTK object crosses to a worker thread or the FFI
  boundary.
- A call can't be cancelled. When the app ends it waits for a write that has begun, and drops jobs
  that have not. A write is never repeated by the app itself.
- After a trap the store handle is unusable. The app does not open it again: it reports that the
  last change may or may not be saved and asks for a restart. The core leaves the lock of a transaction
  that trapped held, because its memory can't be trusted to roll back. The app drops that lock itself
  (`linux/src/lock.rs`), as the system does when a program ends, so that other programs can write again.
  Another caller of the C ABI has to do the same or end its process.
- After a successful mutation, Linux refreshes from core data. The core does not push widget updates:
  the app asks for `data_version` once a second and when its window becomes active, and reads again
  if the version moved. `data_version` does not notice that the file was moved away or replaced, so
  the app also compares the file's device and inode. A refresh waits while a menu or form is open or
  a click is under way.
- Requests to refresh are merged: one runs and at most one waits. If a write was answered while the
  board was being read, the read is thrown away and repeated, because it may be older than what the
  window shows already.
- Every read is its own transaction. The app asks for the version before the reads, and reads again
  if a commit came in between and the parts don't fit together.
- The app saves a task with `update_task_checked`, with the values that the edit started from as
  `base`. On a conflict nothing is written until the person chooses between their values and the
  stored ones. "Keep mine" is checked again, against the values that were shown.
- `move_task` has no such check. The app reads the task again right before the move and treats a lane
  that is not the expected one as a conflict. A move by another program between that read and
  `move_task`, usually within some milliseconds, is overwritten without a word. The same gap exists
  for a task that is archived elsewhere just before `update_task_checked`.
- ABI 1 permits only additive, documented methods without changing existing signatures or
  meanings. A breaking signature or semantic change requires a new ABI version and a coordinated
  Linux update. Capability absence is reported as `unsupported`, never as a false success.

## 7. Compatibility requirements

### 7.1 OpenBoard behavior

For the operations implemented by a phase, Blood must match OpenBoard's observable domain
behavior, including:

- stable opaque ids, project keys, per-project task numbers, display ids, and ordering;
- the lane/status invariants, default lanes, completion timestamps, archive/restore behavior,
  label/module ownership checks, and validation/defaults;
- editable-field patch behavior so an editor does not overwrite unrelated concurrent changes;
- history with its merging of consecutive text edits, actor/outcome metadata, and restoration as a
  new edit;
- claim ownership/session rules, without changing surrounding agent tools.

Compatibility is tested at the domain/API level, not by requiring Blood's physical storage to
match OpenBoard's SQLite schema.

### 7.2 OpenBoard JSON interchange

BB-5 defines the concrete compatibility tests; the normative version, opaque-collection,
extension, and scoped sanitization policy lives in
[`openboard-json-policy.md`](openboard-json-policy.md). The contract requires:

- Recognize `format: "openboard"` and a numeric `version`; use the reference source's supported
  version range at implementation time. The checked-in sample is version 7, while the reference
  source currently has a later `VERSION`; the sample is a legacy-input fixture, not a statement
  that version 7 is newest.
- Accept older supported files with the reference defaulting rules: missing lanes are placed by
  status, missing keys/numbers/themes/history metadata receive defaults, and legacy priority
  `normal` maps to `none`. Reject an unsupported newer version with `import` rather than
  misreading it.
- Preserve known field names, lowercase enum values, optional/null distinctions, ids, numbers,
  ordering, and history where the corresponding feature is implemented. Follow OpenBoard's
  merge/replace atomicity and validation behavior for `import_json` when that operation is
  implemented.
- A store export writes its tasks' history, oldest first; project, lane, label, and module history
  is not exported. A store import requires `task_id`, `at`, and `field` in every history entry.
  `Replace` replaces all task history with the file's and adds `deleted` entries for the records it
  removes; `Merge` replaces the history of the tasks the file has entries for and records nothing
  else. Entries of tasks not in the store afterwards are dropped.
- Do not silently drop fields for unsupported features. See
  [`openboard-json-policy.md`](openboard-json-policy.md) for the opaque-collection, unknown
  extension, and scoped secret-stripping rules. Any Blood-specific extension is versioned and
  excluded from OpenBoard-compatible output unless explicitly requested.
- Never export claim keys, machine-local repository paths, attachment bytes, or other local
  secrets. Imported stale claims become idle; a live claim in the destination is not overwritten
  by a file.
- Round-trip `samples/sample-data.json` and legacy/edge-case fixtures through the domain model.
  Compare imported/exported domain snapshots and behavior, not physical storage bytes.

JSON compatibility is independent of the selected storage adapter. The same compatibility suite
must run against the in-memory and the data file adapter.

### 7.3 Rattleboard reference only

Rattleboard's documentation informs the vocabulary and rules for task ids, lane status, priority,
type, labels/modules, history, archive/restore, and claims. Its JSONL store, command-line flags,
MCP tools, and proof system are not compatibility targets. Rattleboard's documented ability to
export OpenBoard-shaped files may be used as an additional fixture reference, but it does not
select Blood's storage format or require a Rattleboard dependency.

### 7.4 Surrounding tools

SQLite, Git, GTK, and packaging remain the surrounding tools. Any later integration must use the
existing tools through explicit adapter/service boundaries; this contract does not authorize
replacing them, changing their behavior, or adding a competing packaging system.

## 8. Explicit non-goals

For this document and the initial MVP, the following are non-goals:

- Opening OpenBoard's own data file in place. JSON import covers moving the data.
- Implementing the domain model, in-memory store, JSON compatibility suite, or Linux connection
  in this document (BB-3, BB-4, BB-5, and BB-6 respectively).
- Porting Rattleboard's CLI, MCP server, proof system, or JSONL storage, or making Rattleboard a
  runtime dependency.
- Replacing the original OpenBoard core or Linux frontend before the controlled cutover, or
  retiring the reference implementation (BB-17 through BB-19).
- Implementing GTK widgets, board/task views, themes, rendering, native UI engine selection, or
  full Linux frontend parity (BB-7, BB-14, and BB-15).
- Implementing cycles, pins, attachments, or connectors/sync. Search was added by BB-11 (section 4.5),
  links and evidence by BB-12, claims by BB-10 (section 4.4), Git repositories and commits by BB-13
  (section 4.6).
- Changing packaging, installation, release, account/cloud, analytics, or sync infrastructure.

These are scope boundaries, not permission to lose data or break an operation that a later phase
has promised to support.

## 9. Verification and follow-up

Subsequent implementation must add tests for:

1. Domain invariants and defaults in Blood, with OpenBoard behavior as the oracle.
2. Equivalent behavior through the in-memory and persistent adapters.
3. OpenBoard JSON fixtures, including the version-7 sample, legacy defaults, invalid references,
   future versions, merge/replace atomicity, and unsupported-extension handling.
4. C ABI version checks, JSON success/error envelopes, malformed input, null/invalid handles,
   string/handle ownership, and contained traps.
5. Atomic ordering/status changes, history restoration, archive/restore, and claim ownership when
   those features are implemented.

An open decision for the supervisor and follow-up tasks is whether a separate agent/CLI program is
needed to claim tasks and for other operations that the app does not have. The OpenBoard JSON version and extension policy is defined in
[`openboard-json-policy.md`](openboard-json-policy.md), with remaining implementation deltas
tracked for BB-45 and BB-21. They do not block this interface document.
