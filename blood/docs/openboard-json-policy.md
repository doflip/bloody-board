# OpenBoard JSON version and extension policy

Status: normative policy for BB-40. Behavioral oracle: `core/src/transfer.rs` (with supporting rules in `core/src/model.rs`, `core/src/db.rs`, and `core/src/attachments.rs`).

This policy governs OpenBoard JSON interchange only. **BB-40 selects no production storage format** (BB-8 chose SQLite; see `core-interface.md` section 5.2). The converter deltas for BB-45 and the domain-store `Replace`/`Merge`/export integration for BB-21 are reconciled in Section 4; later-phase domain features (links in BB-12, and cycles/pins/attachments/bundles) remain deferred to their respective phases.

## 1. Envelope and version policy

### Format, versions, and errors

- **Required format marker**: `format` must equal `"openboard"` (`FORMAT` at `core/src/transfer.rs:18`, checked in `validate` at `core/src/transfer.rs:625-627`). Any other value fails with error kind `import` (`Unknown file format '<value>'.`).
- **Output version**: exports always emit `version: 15` (`VERSION` at `core/src/transfer.rs:27`, written by `build_export_file` at `core/src/transfer.rs:135`).
- **Supported input version range (`0..=15`)**:
  - `version == 0`: **accepted by the oracle**. `ExportFile.version` is `u32` (`core/src/transfer.rs:71`) and `validate` checks only `file.version > VERSION` (`core/src/transfer.rs:628-633`) with no lower-bound check. A version-`0` document is normalized as a pre-v8 / pre-v9 / pre-v10 legacy file: empty project icons become `"folder"` (`transfer.rs:394-398`), existing tasks preserve `commit_id`/`commit_date` on merge (`transfer.rs:566-571`), and `set_task_agent` is skipped (`transfer.rs:577-579`). See Section 2 for the `version < 9` new-task quirk.
  - `1 <= version <= 15`: accepted with the cumulative legacy rules in Section 2.
  - `version > 15`: rejected with error kind `import` (`This file was exported by a newer OpenBoard (format version <n>).`, `core/src/transfer.rs:628-633`).
  - Missing, negative, non-integer, or out-of-range `version`: rejected during JSON deserialization with error kind `import` (`core/src/transfer.rs:254-255, 377-378`).
- **Error kind**: all malformed JSON, envelope, version, validation, and missing-project import failures return error kind `import` (`CoreError::Import`, `core/src/transfer.rs:699-701`). Rejected imports execute no store mutation (`core/src/transfer.rs:381-543`, rollback on drop).

### Top-level fields (`ExportFile`, `core/src/transfer.rs:69-95`)

| Field | Status | Oracle type / default | Notes |
| --- | --- | --- | --- |
| `format` | required | `String` | Must be `"openboard"`. |
| `version` | required | `u32` | Input `0..=15`; output `15`. |
| `exported_at` | required | `i64` | Unix epoch milliseconds (`db::now_millis()`, `transfer.rs:136`). |
| `projects` | required | `Vec<Project>` | Must be a JSON array. |
| `tasks` | required | `Vec<TaskItem>` | Must be a JSON array. |
| `lanes` | optional | `Vec<Lane>` (`[]`) | `#[serde(default)]`; explicit non-array (including `null`) fails deserialization. |
| `labels` | optional | `Vec<TaskLabel>` (`[]`) | Same. |
| `cycles` | optional | `Vec<Cycle>` (`[]`) | Same. |
| `modules` | optional | `Vec<Module>` (`[]`) | Same. |
| `pins` | optional | `Vec<Pin>` (`[]`) | Same. |
| `history` | optional | `Vec<TaskChange>` (`[]`) | Same. |
| `links` | optional | `Vec<ItemLink>` (`[]`) | Same. |
| `outside_links` | optional | `Vec<OutsideLink>` (`[]`) | Same (added v13). |
| `attachments` | optional | `Vec<Attachment>` (`[]`) | Same (added v15; metadata only). |

Exports always emit all 14 top-level keys (using `[]` for empty collections). `export_project` (`core/src/transfer.rs:102-105`) uses the same envelope scoped to one project; `build_export_file` (`core/src/transfer.rs:107-149`) filters `history`, `links`, `outside_links`, and `attachments` to the exported `task_id` set (and requires both `source_item` and optional `target_item` to be exported for `links`).

Note on naming: Rust's `transfer::export_snapshot` (`core/src/transfer.rs:156-169`) is an internal helper for bundle export that serializes the full `ExportFile`; it is distinct from Blood's domain-only `export_snapshot`.

### Import modes

- `ImportMode::Replace` (`core/src/transfer.rs:31-36, 382-388`): runs `record_replaced` (`transfer.rs:335-374`), clears `attachment`, `outside_link`, `item_link`, `task_change`, `pin`, `task`, `label`, `cycle`, `module`, `lane`, and `project` inside the write transaction, then loads the file. Clearing `attachment` rows does not delete attachment files on disk (`transfer.rs:952`).
- `ImportMode::Merge` (`core/src/transfer.rs:35, 382`): upserts matching ids, retains unmentioned store rows, allows `lane`/`label`/`cycle`/`module`/`task` to reference projects already in the store (`db::project_exists`, `transfer.rs:409-442, 549-554`), and preserves store-local live claims, pre-v9 agent fields, pre-v10 commit metadata, and task-number high-water marks.

## 2. Legacy normalization matrix (v1..v14, plus v15 baseline)

Version introductions below follow `core/src/transfer.rs:19-27`. Unless noted as version-gated, rules apply to all accepted input versions (`0..=15`).

| Version | Introduced | Oracle import / normalization behavior | Citations |
| --- | --- | --- | --- |
| `0`–`1` | Base `projects`, `tasks`, envelope | Absent optional collections default to `[]`. Project `notes`/`archived` default `""`/`false`; task `notes`/`label_ids`/`due_date`/`completed_at` default `""`/`[]`/`null`/`null`. `validate` checks non-empty trimmed `project.name`, `lane.name`, `label.name`, `cycle.name`, `module.name`, `task.title` (keeping the original string except `project.icon` v8+ and `attachment.filename`), valid `task.due_date` (`YYYY-MM-DD`), and unique ids for projects, lanes, labels, tasks, and attachments (not cycles or modules). | `transfer.rs:69-95, 624-673`; `model.rs:30-37, 309-345` |
| `2` | Lanes | If a project ends up with no lanes, `insert_default_lanes` creates `Backlog`, `To Do`, `In Progress`, `Done`. `lane_for` assigns a task to (1) `task.lane_id` if it exists in the same project, (2) the first lane in the project matching `task.status`, (3) default lanes if none exist, or (4) `lanes[0]`. `TaskItem::with_status(lane.status)` sets `status = lane.status`, clears `completed_at` outside Done, preserves `completed_at` (including `None`) on `Done -> Done`, and stamps `now_millis()` on non-Done -> Done. No rule requires exactly one Backlog lane on import (e.g., a project with only a `To Do` lane imports cleanly). | `transfer.rs:444-448, 555-562, 607-622, 915-923`; `model.rs:478-485`; `db.rs:1402-1416` |
| `3` | Project keys, colors, task numbers, labels, 5 priorities | `project.key`: `normalized_key` (1–5 ASCII alnum starting with letter, uppercased), else `suggested_key(project.name)` (word initials or first 3 chars, fallback `"PRJ"`), deduplicated with `db::unique_key` excluding `project.id`. `project.color`: `non_empty_or(color, PROJECT_COLORS[index % 8])`. Task `number`: numbered tasks (`> 0`) placed first, `db::sync_next_number` advances counter above max, then unnumbered tasks (`<= 0`) receive sequential numbers via `db::take_task_number`. Duplicate positive `task.number` is not rejected by `validate`/`import`. `label_ids`: missing or cross-project label ids are silently dropped; `label.color` is not restricted to a palette on import. `priority`: required field; legacy `"normal"` is deserialized as `NoPriority` and re-exported as `"none"`. | `transfer.rs:390-392, 399, 450-462, 581-587`; `model.rs:19-27, 421-442`; `db.rs:1315-1353` |
| `4` | Task kinds, cycles, modules | `task.kind` defaults to `"task"`. `cycles`: `required_text(name)` and `validate_cycle_dates(start_date, end_date)` (both valid `YYYY-MM-DD` and `start_date <= end_date`); missing/cross-project `task.cycle_id` is silently cleared to `None`. `modules`: `required_text(name)`; missing/cross-project `task.module_id` is silently cleared to `None`. | `transfer.rs:557-560, 655-661`; `model.rs:236-243, 664-671` |
| `5` | Project themes | `theme_colors` defaults `[]`, validated/normalized to at most 3 uppercase `#RRGGBB` entries (invalid theme fails with `import`). `theme_mode` defaults `"auto"`; `theme_intensity` defaults `50` (clamped `0..=100`); `theme_grain` defaults `0` (clamped `0..=100`). | `transfer.rs:400-403`; `model.rs:50-60, 216-228` |
| `6` | Sidebar pins | Pins referencing a missing or cross-project `task`/`cycle`/`module` are dropped (not an error). Importing a pin for an `(kind, item_id)` already pinned under a different `id` replaces the existing pin. | `transfer.rs:483-492` |
| `7` | Task history | `TaskChange` `old_value`/`new_value` default `""`. On export, `seq` is set to `0` and omitted (`skip_serializing_if = "is_zero"`). On import, for each `task_id` present in `file.history` that exists in the store, all existing `task_change` rows for that task are deleted and replaced by the file's entries via `db::record_change(..., stamped = false)` (ignoring file `seq`, leaving `device`/`clock` empty, assigning fresh store-local `seq`). | `transfer.rs:112-117, 470-480`; `model.rs:365-384`; `db.rs:853-871` |
| `8` | Archived tasks; empty project icon | `task.archived_at` defaults `None`. **Version-gated icon rule**: for `version < 8`, empty/whitespace `project.icon` becomes `DEFAULT_PROJECT_ICON` (`"folder"`); for `version >= 8`, `project.icon` is trimmed and empty is preserved as no icon. | `transfer.rs:393-398`; `model.rs:346, 418` |
| `9` | Agent ownership | `agent` defaults `""`, `agent_session` defaults `""` (`AgentSession::None`). **Version-gated claim rule**: for `version >= 9`, if the task already in store has a holding session (`Working` or `Blocked`), that live claim is left intact; otherwise `imported_claim` normalizes `agent` (invalid -> `("", None)`), forces `None` if `status == Done` or `archived_at.is_some()`, downgrades `Working`/`Blocked` -> `Idle`, keeps `Idle`/`None`, and writes `agent_claim = ""` via `db::set_task_agent`. After all tasks are placed, any store task with `agent_session != ''` that is archived, `status = 'done'`, or in a `done` lane has `agent_session` and `agent_claim` cleared to `''`. **Pre-v9 quirk**: for `version < 9`, `set_task_agent` is skipped; existing rows keep stored agent/session/claim (`write_task` omits them on `ON CONFLICT DO UPDATE`), whereas a brand-new task carrying rogue `agent`/`agent_session` in a `<9` file would be inserted verbatim by `write_task` without `imported_claim`. | `transfer.rs:464-468, 563-564, 576-579, 591-600`; `model.rs:347-359, 650-662`; `db.rs:1528-1581` |
| `10` | Commit metadata | `commit_id`/`commit_date` default `None`. **Validation runs on all versions when present**: both must be set or both absent; `commit_id` must be 40 or 64 ASCII hex chars; `commit_date` must be exact 25-char ASCII `YYYY-MM-DDTHH:MM:SS[+-]HH:MM` with valid date/time bounds. **Version-gated merge rule**: for `version < 10`, an existing task retains its stored `commit_id`/`commit_date` because older exports cannot express an intentional unlink. | `transfer.rs:566-571, 664-665`; `model.rs:681-711` |
| `11` | History actor | `TaskChange.actor` defaults `""`. | `model.rs:374-375`; `transfer.rs:900-928` |
| `12` | Work item links | Export filters to links whose `source_item` and optional `target_item` are exported. Import drops (does not error on) missing `source_item`, self-links, `blocks`/`relates` with `target_ref` set or missing `target_item`, and `evidence` with `target_item` set or blank `target_ref`. | `transfer.rs:118-124, 494-513` |
| `13` | History outcome and outside links | `TaskChange.outcome` defaults `""`. `outside_links` export filters to exported `task_id`s; import normalizes `connector` via `normalize_agent`, and drops invalid connector, blank `outside_id`, missing `task_id`, or uniqueness clash with a different `id` on `(connector, outside_id)` or `(task_id, connector)`. | `transfer.rs:125-128, 515-523`; `model.rs:379-380` |
| `14` | Archived modules | `module.archived` defaults `false`. | `model.rs:286-287` |
| `15` | Attachment metadata | Metadata only; bytes remain in `attachments/<storage_key>`. Export filters to exported `task_id`s. `validate` **fails the whole import** (`import`) for blank `id`, invalid `filename` (empty, `.`, `..`, `/`, `\`, `\0`, control chars), invalid flat `storage_key` (`<uuid32>` or `<uuid32>.<ext>` lowercase hex / 1–16 alnum ext), `size_bytes` outside `0..=100 MiB`, duplicate `id`, or duplicate `storage_key`. `import` **drops** orphan `task_id` and `storage_key` clashes with a different `id`, trims `filename`, and fills blank `mime_type` via `attachments::mime_type_for`. | `transfer.rs:129-132, 525-542, 676-695`; `model.rs:201-213`; `attachments.rs:32-90` |

## 3. Extension and opaque-collection policy (no silent data loss)

### (a) Known OpenBoard collections not yet domain behavior in Blood

Six v15 collections are modeled in OpenBoard's `ExportFile` (`core/src/transfer.rs:78-94`) but are not held in Blood's `Snapshot`: `cycles`, `pins`, `history`, `links`, `outside_links`, and `attachments` (metadata). Of these, task `history` is domain behavior of the store (`core-interface.md` sections 3.3 and 7.2): `import_json`/`export_json` read and write it as entries, keeping only `task_id`, `at`, `field`, `old_value`, `new_value`, `actor`, and `outcome`. The rules below for transfer round trips apply to it in the converter only.

- On transfer round trips (`import_openboard` -> `export_openboard`), these collections **must be preserved opaquely** without silently dropping entries or unknown member fields (subject to the scoped stripping rules in 3(c)).
- Preserving a collection opaquely does **not** imply domain parity (querying, mutating, referential cascading, or bundle file copying).

### (b) Unknown extension fields

- **OpenBoard oracle contrast**: Rust's `serde`-derived `ExportFile` and record structs do not use `#[serde(flatten)]`, so unknown top-level and record-level fields are ignored during deserialization and omitted on re-export.
- **Bloody Board policy (intentionally lossless)**:
  - `export_openboard` **must preserve** unknown top-level and record-level extension fields (preserving member order and values, including `null`).
  - `export_snapshot` (Blood's domain-only encoder, distinct from Rust's internal bundle helper) **explicitly omits** all source extensions and emits clean v15 OpenBoard JSON with empty arrays for the collections `Snapshot` does not hold.
  - Future **Blood-specific extensions** must live under a dedicated, versioned namespace (e.g., an object keyed `"bloody_board"` with an explicit version field) and **must be excluded** from OpenBoard-compatible output unless explicitly requested.

### (c) Forbidden local and secret data (scoped rules, not blind recursion)

Forbidden fields must **never** be exported or retained in transfer DOM state. Removal **must use scoped path/entity rules** — never blind recursive deletion of generic key names (like `"data"`, `"bytes"`, `"content"`, or `"repository"`) inside unrelated unknown extensions or nested extension objects.

| Forbidden data | Oracle behavior | Normative scoped Blood rule |
| --- | --- | --- |
| Claim keys (`agent_claim`, `claim_key`) | `TaskItem.agent_claim` has `#[serde(default, skip_serializing)]` (`model.rs:357-358`); `set_task_agent` clears it to `""` on import (`transfer.rs:579`). | Strip `agent_claim` and `claim_key` at `tasks[*]` (and never emit them from domain records). Do not delete unrelated nested extension keys. |
| Machine-local repository paths | Stored only in separate table `project_repository` (`db.rs:286-287`); never part of `ExportFile` or `build_export_file`. | Strip `repository`, `repository_path`, `repo_path`, `local_repository_path` at top level and at `projects[*]` directly — not inside unrelated unknown extension objects (e.g., `future_extension.repository` stays intact). |
| Store-local history metadata | `build_export_file` zeroes `history[*].seq` (`transfer.rs:116`), omitted by `skip_serializing_if = "is_zero"` (`model.rs:382`). `device`, `clock`, `origin`, `old_raw`, `new_raw`, and `reason` are absent from `TaskChange` (`model.rs:365-384`). | Strip `seq`, `device`, `clock`, `origin`, `old_raw`, `new_raw`, and `reason` at `history[*]` directly — not globally across unrelated objects. |
| Store-local tables (`device`, `connector_state`, `change_feed`, `field_clock`, `entity_change`) | Never read or emitted by `build_export_file` (`transfer.rs:107-149`; `db.rs:378-388, 731-741`). | Never export or serialize into OpenBoard JSON. |
| Attachment bytes / payloads | Bytes stay in `attachments/<storage_key>` on disk (or in a portable bundle's `attachments/` directory, `transfer.rs:173-232`); `Attachment` (`model.rs:205-213`) holds metadata only. | Strip `bytes`, `data`, `content`, `content_base64`, `file_bytes`, `file_data`, `attachment_bytes`, `attachment_data` at `attachments[*]` top-level members only — **not** recursively inside nested unknown extension objects under `attachments[*]` and **not** globally across unrelated top-level/record extensions. |

## 4. Open compatibility deltas for BB-45 and BB-21

**Already aligned in `blood/core/transfer.blood`** (no action needed unless refactoring):

- Envelope checks: `format == "openboard"`, `version` accepts `0..=15` and rejects `> 15`, emits `version: 15`, requires `exported_at`/`projects`/`tasks`, validates optional collections are arrays (`transfer.blood:15-16, 258-278`).
- Invalid `project.key` fallback to `suggest_project_key` and suffix collision handling (`transfer.blood:363-372`, tested at `transfer_tests.blood:174-177`).
- Cross-project / missing `task.lane_id` fallback to same-status lane or first project lane (`transfer.blood:522-538`, tested at `transfer_tests.blood:179-186`).
- `priority: "normal"` -> `NoPriority` (`"none"`), pre-v8 empty icon -> `"folder"`, v8+ empty icon preserved, theme color validation and intensity/grain clamping, and `version >= 9` stale claim downgrade to `Idle` / `Absent` (`transfer.blood:298-304, 379-396, 801-807`).

### BB-45 checklist (converter and policy reconciliation in `blood/core/transfer.blood`)

Status: items 1-8, 10, 11 and 14 are **resolved** (converter now matches the oracle); items 9, 12, 13 and 15 are **deliberate Blood strictness choices** that stay. Tests live in `blood/core/transfer_tests.blood`.

1. **Backlog lane cardinality** — RESOLVED. Import accepts projects with `0` or `>1` Backlog lanes (a `To Do`-only project imports as-is; Backlog lanes sort first, no default lanes are added when any lane exists). Live-mutation invariants (`create_lane`, `delete_lane`, lane moves in `model.blood`/`store.blood`) are unchanged; `store_tests`-level coverage confirms a snapshot without Backlog accepts task creation, lane creation, and moves.
2. **`task.module_id` / `task.label_ids`** — RESOLVED. Missing or cross-project `module_id` is cleared to `None`; missing or cross-project label ids are dropped, deduplicated, keeping first-seen order (OpenBoard's SQLite returns them sorted; Blood keeps file order, see 14).
3. **`task.cycle_id`** — RESOLVED. Cleared to `None` unless a parsed same-project cycle carries the id.
4. **`cycles` validation** — RESOLVED. Each cycle needs `id`, `project_id` (present in the file), non-blank trimmed `name`, valid `YYYY-MM-DD` `start_date`/`end_date` with `start <= end`, and `sort_order`; failures are `Import` errors. Cycles stay opaque in the DOM.
5. **`label.color`** — RESOLVED. Any string is accepted on import; live creation (`model.blood` `normalize_label_color`) still enforces the palette.
6. **`task.completed_at`** — RESOLVED. Mirrors `with_status`: cleared outside Done, preserved (including `None`) on Done -> Done, stamped with `now_ms` on non-Done -> Done (stray values overwritten). `import_openboard_at(text, now_ms)`, `import_snapshot_at(text, now_ms)` and `snapshot_from_openboard_at(document, now_ms)` take the clock; `import_openboard`, `import_snapshot` and `snapshot_from_openboard` default `now_ms` to the document's `exported_at` (deterministic, no wall clock inside the converter).
7. **`commit_id` / `commit_date`** — RESOLVED (updated in BB-21). Validated on all versions when present (both or neither; `commit_id` 40 or 64 ASCII hex; `commit_date` exactly 25 ASCII chars `YYYY-MM-DDTHH:MM:SS[+-]HH:MM` with valid calendar and time bounds), mirroring `validate_commit_metadata` (`model.rs:681-711`); failures are `Import`. Brand-new tasks on `version < 10` now keep validated `commit_id`/`commit_date` if present (matching the oracle), while `Merge` preserves stored `commit_id`/`commit_date` on `version < 10` updates (`transfer.rs:566-571`).
8. **Duplicate positive `task.number` / duplicate `module.id`** — RESOLVED. Duplicate numbers are accepted and the sequence still advances above the maximum; a repeated `module.id` is an upsert (last record wins, keeps the first slot), so `Snapshot.modules` never holds duplicate ids.
9. **Blank entity `id`s** — KEPT STRICT (deliberate). Blood rejects blank/whitespace ids on projects, lanes, labels, modules, tasks and attachments; the oracle only checks attachment ids. Blank ids are never valid domain identity in Blood.
10. **`attachments` metadata** — RESOLVED. Validated like `transfer.rs:676-695` / `attachments.rs:32-90`: non-blank `id`; `filename` trimmed non-empty, not `.`/`..`, no `/`, `\`, NUL or control characters (C0, DEL, C1); flat lowercase-hex `<uuid32>` or `<uuid32>.<ext>` `storage_key` (ext 1-16 lowercase ASCII alphanumerics); `0 <= size_bytes <= 104857600`; unique `id`; unique `storage_key`; `task_id`, `mime_type`, `created_at` present. Orphan-task/clash dropping and MIME filling remain BB-21 (attachments are still opaque).
11. **Sanitization scope** — RESOLVED. Replaced blind recursion with scoped rules (Section 3(c)): `tasks[*]` direct `agent_claim`/`claim_key`; top-level and `projects[*]` direct `repository`, `repository_path`, `repo_path`, `local_repository_path`; `history[*]` direct `seq`, `device`, `clock`, `origin`, `old_raw`, `new_raw`, `reason`; `attachments[*]` direct `bytes`, `data`, `content`, `content_base64`, `file_bytes`, `file_data`, `attachment_bytes`, `attachment_data`. Nothing else is stripped (e.g. `future_extension.data`, `attachments[0].future_ext.data` survive).
12. **Pre-v9 rogue `agent`/`agent_session`** — KEPT (deliberate). Blood forces `agent = ""` and `agent_session = Absent` for `version < 9`, so a new task cannot smuggle ownership; this diverges from the oracle's `write_task` quirk (Section 2, v9) on purpose.
13. **Trimming** — KEPT (deliberate). Blood stores normalized trimmed `project.name`, `project.color`, `project.icon`, `lane.name`, `label.name`, `module.name`, `task.title`; the oracle validates without storing the trimmed string.
14. **Duplicate keys in opaque collections / `label_ids` order** — RESOLVED. `ensure_unique_keys` now runs on each element of `cycles`, `pins`, `history`, `links`, `outside_links` and `attachments` (non-object elements are rejected). `label_ids` keep first-seen order (deliberate; the oracle's SQLite read-back sorts them).
15. **Project key suffix exhaustion** — KEPT (deliberate). `transfer_unique_project_key` returns a bounded `Import` error once the suffix would exceed the 5-character key budget, instead of an unbounded loop.

### BB-21 checklist (store execution, merge, and bundle integration)

Status: core domain-store execution, `Replace`/`Merge` semantics, `export_json`/`export_project_json`, ID counter advancement, and compatibility tests are **implemented and tested** in `blood/core/transfer.blood` and `blood/core/compat_store_tests.blood`. Task history import and export are implemented too (`blood/core/history.blood`, `blood/core/history_tests.blood`). Items tied to unmodeled later-phase domain entities remain explicitly deferred to BB-12 (links) and later cycle/pin/attachment/bundle phases.

1. **Transactional `Replace` / `Merge`**: IMPLEMENTED & TESTED for current domain entities (`import_json_at`, `import_json`, `ImportMode`, `ImportSummary` in `transfer.blood`; tested in `compat_store_tests.blood`) — runs atomically inside `Storage.begin`/`commit` with full rollback on error and `data_version` preservation on failure. `Replace` also records `deleted` history entries for the records it removes, as `record_replaced` does. **Deferred**: change-feed tracking and disk-backed attachment metadata clearing belong to later sync/change-feed and attachment phases.
2. **Merge-mode existing-project and reference resolution**: IMPLEMENTED & TESTED for `project`, `lane`, `label`, `module`, `cycle` (file-validated), and `task` (`project.key` deduplication excluding self, store-only project references, and `task.lane_id`/`module_id`/`label_ids` resolution against the merged store). **Deferred**: resolving `task.cycle_id` against pre-existing store-only cycles awaits cycles becoming a stored domain entity (currently `task.cycle_id` is validated against `cycles` in the imported file, and `export_json_at` emits `cycles: []`).
3. **Merge-mode state preservation**: IMPLEMENTED & TESTED — preserves existing `live_claim` (`Working`/`Blocked`) on v9+ updates, downgrades stale v9+ file claims to `Idle`, preserves existing `agent`/`agent_session` on `version < 9` updates (brand-new `< 9` tasks still get `""`/`.Absent`), preserves existing `commit_id`/`commit_date` on `version < 10` updates while keeping validated commits on brand-new `< 10` tasks and updating/clearing on `version >= 10`, preserves `next_number` high-water marks across merges, and clears `agent_session` to `.Absent` on any store task that ends up archived, `Done`, or in a `Done` lane (including store-only tasks whose lane is retyped to `Done`, `transfer.rs:464-468`). **Deferred**: `agent_claim` secret storage awaits the task-claims domain phase.
4. **History replacement & `export_project`**: IMPLEMENTED & TESTED for history — `export_json_at`, `export_json`, `export_project_json_at`, and `export_project_json` (canonical v15 JSON, `ErrorKind::NotFound` for missing project, single-project scoping of project/lanes/labels/modules/tasks and of their task `history`, oldest first). Import requires `task_id`, `at`, and `field`, assigns new store-local `seq` values, and ignores raw values and other members; `Replace` replaces all task history, `Merge` replaces it for the tasks the file has entries for, and entries of tasks not in the store are dropped. **Deferred**: filtering `links`/`outside_links` belongs to **BB-12 (links)**; filtering `attachments`/`cycles`/`pins` belongs to their respective domain phases.
5. **Opaque collection filtering**: **Deferred** — `cycles`, `pins`, `links`, `outside_links`, and `attachments` remain validated/preserved opaquely in `transfer.blood` (`import_openboard_at`/`export_openboard`, which preserve `history` the same way); domain drop/clash/MIME-fill rules (`transfer.rs:483-542`) belong to **BB-12** and the later pin/cycle/attachment domain phases.
6. **Bundles and ID allocation**: PARTIALLY IMPLEMENTED — safe `next_*_id` counter advancement strictly above `"<prefix>-<n>"` IDs and collection lengths is **implemented and tested** for both `Replace`/`Merge` store imports and standalone `import_openboard`/`import_snapshot` (preventing post-import `create_*` collisions). **Deferred**: portable bundle directories (`write_bundle`, `read_and_validate_bundle`, `stage_bundle_attachments`, `transfer.rs:173-334`) belong to the later attachments/bundles phase.

**Non-goal reminder**: neither this document, BB-45, nor BB-21 selects a persistent storage format; BB-8 does.
