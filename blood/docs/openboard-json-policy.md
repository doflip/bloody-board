# OpenBoard JSON version and extension policy

Status: normative policy for BB-40. Behavioral oracle: `core/src/transfer.rs` (with supporting rules in `core/src/model.rs`, `core/src/db.rs`, and `core/src/attachments.rs`).

This policy governs OpenBoard JSON interchange only. **BB-40 selects no production storage format** (SQLite, JSONL, and JSON persistence remain undecided under BB-8). Remaining implementation mismatches are tracked in Section 4 for BB-45 (converter/policy) and BB-21 (store merge/bundle integration).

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

Six v15 collections are modeled in OpenBoard's `ExportFile` (`core/src/transfer.rs:78-94`) but are not yet domain behavior in Blood's `Snapshot`: `cycles`, `pins`, `history`, `links`, `outside_links`, and `attachments` (metadata).

- On transfer round trips (`import_openboard` -> `export_openboard`), these collections **must be preserved opaquely** without silently dropping entries or unknown member fields (subject to the scoped stripping rules in 3(c)).
- Preserving a collection opaquely does **not** imply domain parity (querying, mutating, referential cascading, or bundle file copying).

### (b) Unknown extension fields

- **OpenBoard oracle contrast**: Rust's `serde`-derived `ExportFile` and record structs do not use `#[serde(flatten)]`, so unknown top-level and record-level fields are ignored during deserialization and omitted on re-export.
- **Bloody Board policy (intentionally lossless)**:
  - `export_openboard` **must preserve** unknown top-level and record-level extension fields (preserving member order and values, including `null`).
  - `export_snapshot` (Blood's domain-only encoder, distinct from Rust's internal bundle helper) **explicitly omits** all source extensions and emits clean v15 OpenBoard JSON with empty arrays for unmodeled collections.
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

### BB-45 checklist (converter and policy mismatches in `blood/core/transfer.blood` / `blood/core/model.blood`)

1. **Backlog lane cardinality too strict**: `ensure_project_lanes` (`transfer.blood:603-622`) calls `normalize_project_lanes` (`model.blood:490-516`), rejecting projects with `0` or `>1` Backlog lanes. The oracle accepts projects without a Backlog lane (e.g., `core/src/transfer.rs:918`).
2. **`task.module_id` and `task.label_ids` reject instead of filtering**: `normalize_imported_tasks` (`transfer.blood:688-705`) calls `normalize_task` (`model.blood:590-619`) and `normalize_task_labels` (`model.blood:565-587`), rejecting missing/cross-project references (tested at `transfer_tests.blood:150-151`). The oracle silently drops missing/cross-project `module_id` (`transfer.rs:559-560`) and `label_ids` (`transfer.rs:581-587`).
3. **`task.cycle_id` reference filtering missing**: `parse_task` (`transfer.blood:476`) keeps arbitrary `cycle_id` values without filtering against same-project `cycles`, unlike `transfer.rs:557-558`.
4. **`cycles` validation missing**: Blood does not validate `cycle.name` (`required_text`) or `validate_cycle_dates(start_date, end_date)` (`transfer.rs:655-658`).
5. **`label.color` palette check too strict**: `parse_label` (`transfer.blood:424`) calls `normalize_label_color` (`model.blood:436-443`), rejecting non-palette tokens on import; the oracle does not restrict `label.color`.
6. **`task.completed_at` mismatch on Done transition**: `import_snapshot_document` (`transfer.blood:793-799`) retains any `Some(completed_at)` on non-Done tasks entering a Done lane and falls back to `task.created_at`. The oracle calls `TaskItem::with_status(lane.status)` (`transfer.rs:562`, `model.rs:478-485`), stamping current `now_millis()` on non-Done -> Done and keeping `completed_at` (including `None`) on `Done -> Done`. (Pass clock/timestamp explicitly into the pure converter.)
7. **`commit_id` / `commit_date` validation missing**: `parse_task` (`transfer.blood:453-456`) does not enforce `validate_commit_metadata` pairing, 40/64 hex length, or 25-char ISO-8601 timestamp format across all versions (`transfer.rs:664-665`, `model.rs:681-711`).
8. **Duplicate positive `task.number` and duplicate `module.id` stricter than oracle**: `check_task_numbers` (`transfer.blood:634-646`, tested at `transfer_tests.blood:156`) and `import_snapshot_document` (`transfer.blood:771-773`) reject duplicates that the oracle's `validate`/`import` accept (`transfer.rs:659-661`).
9. **Blank entity `id` checks stricter than oracle**: `model.blood` `require_id` rejects blank/whitespace ids on projects, lanes, labels, modules, and tasks (`model.blood:445-600`); the oracle checks `required_text` on `id` only for attachments (`transfer.rs:677`).
10. **`attachments` metadata validation missing**: Blood does not enforce the oracle's strict attachment checks (`id`, `filename`, flat `<uuid32>[.<ext>]` `storage_key`, `0..=MAX_ATTACHMENT_BYTES`, unique `id`, unique `storage_key`, `transfer.rs:676-695`). Updating this requires updating the minimal fixture in `EXTENSION_V7` (`blood/core/transfer_tests.blood:15`).
11. **Sanitization scope too broad and misses `history[*].seq`**: `sensitive_key`, `sanitize_json`, `attachment_payload_key`, `sanitize_attachment_json`, and `sanitize_document` (`transfer.blood:932-1009`) delete keys recursively everywhere (including inside unrelated unknown extensions and nested objects inside `attachments[*]`), and fail to strip `history[*].seq` (plus `device`/`clock`/`origin`/`old_raw`/`new_raw`/`reason`). Replace with the scoped path/entity rules in Section 3(c).
12. **Pre-v9 rogue `agent`/`agent_session` handling**: Blood forces `agent = ""` and `agent_session = .Absent` for `version < 9` (`transfer.blood:459-460`). Keep this safer behavior for newly inserted tasks while documenting the divergence from the oracle's `write_task` quirk (Section 2, v9).
13. **Trimming policy divergence**: the oracle validates `required_text` without storing the trimmed string for `project.name`, `project.color`, `project.icon` (pre-v8), `lane.name`, `label.name`, `cycle.name`, `module.name`, and `task.title` (`transfer.rs:394-399, 634-666`); Blood trims them (`model.blood:445-619`, tested at `transfer_tests.blood:111, 116`). Confirm whether to keep normalized trimming or preserve raw input strings.
14. **Duplicate keys in opaque collections & `label_ids` ordering**: `ensure_unique_keys` (`transfer.blood:240-256`) does not inspect opaque `cycles`/`pins`/`history`/`links`/`outside_links`/`attachments` objects (whereas `serde` rejects duplicate struct fields on all 14 collections). `normalize_task_labels` (`model.blood:582`) preserves first-seen order; SQLite returns `label_ids` sorted lexicographically (`db.rs:1152`).
15. **Project key collision limit**: `transfer_unique_project_key` (`transfer.blood:337-347`) returns an `import` error once `digits.len() >= 5` instead of Rust's unbounded loop (`db.rs:1315-1330`). Keep the bounded error.

### BB-21 checklist (store execution, merge, and bundle integration)

1. **Transactional `Replace` / `Merge`**: execute imports atomically through the `Storage` boundary with rollback on error, `record_replaced`-equivalent change tracking on `Replace`, and clearing attachment metadata without deleting disk files.
2. **Merge-mode existing-project and reference resolution**: allow `lane`, `label`, `cycle`, `module`, and `task` to reference a `project_id` already present in the store, and filter `task.lane_id`/`cycle_id`/`module_id`/`label_ids` against the merged store.
3. **Merge-mode state preservation**: preserve existing `live_claim` (`Working`/`Blocked`), pre-v9 `agent`/`agent_session`/`agent_claim`, pre-v10 `commit_id`/`commit_date`, and `next_number` high-water marks; clear `agent_session`/`agent_claim` on store-only tasks whose lane is retyped to `done` (`transfer.rs:464-468`).
4. **History replacement & `export_project`**: on import, replace stored history for each `task_id` present in `file.history` with empty `device`/`clock` and fresh store-local `seq` (`transfer.rs:470-480`, `db.rs:853-871`). On single-project export, filter `history`, `links`, `outside_links`, and `attachments` to exported `task_id`s (`transfer.rs:102-149`).
5. **Opaque collection filtering**: once `pins`, `links`, `outside_links`, and `attachments` become domain entities, apply the oracle's drop/clash/MIME-fill rules (`transfer.rs:483-542`).
6. **Bundles and ID allocation**: implement `write_bundle`, `read_and_validate_bundle`, and `stage_bundle_attachments` symlink/traversal/size/rollback rules (`transfer.rs:173-334`), and avoid ID collisions in `finish_import_snapshot` (`transfer.blood:707-715`).

**Non-goal reminder**: neither this document nor BB-45 selects a persistent storage format; BB-8 remains open.
