# Rattleboard Linux frontend improvements — BB-22 evaluation

Status: reviewed evaluation; no patches applied. User deferred implementation patches.
Date: 2026-12-28

## Scope and evidence

- Target checkout: `project/bloody-board`, branch `blood/linux-ui-skeleton`, HEAD `c1a1910`.
  The OpenBoard GTK frontend is `linux/src/`; `blood/linux/` is a separate, small Blood-core ABI
  skeleton, not a replacement for the OpenBoard UI.
- Reference inspected read-only: `https://github.com/doflip/rattleboard`, commit
  `7400df7469954c89ac929d8945854f26ec5de692`, cloned only to
  `/tmp/opencode/rattleboard-reference` for inspection. It is not a submodule or dependency.
- Rattleboard's `docs/PORTING.md` says its GTK app was copied from OpenBoard at `b682b3f`.
  That commit is present in the target repository, so the comparison below also uses the
  target's later OpenBoard history rather than treating Rattleboard as current upstream.
- Relevant Rattleboard commits: `941da11` (initial GTK app and draft/merge changes),
  `8ef5f11` (commit UI), and `8b60fd7` (links, blocked marks, and History restore).

No source tests were run because this was a read-only evaluation. Existing tests were inspected;
the proposed tests below are requirements for the later implementation, not claims that they passed.

## Bottom line

The best small, low-risk improvements to port are:

1. **Use field-level concurrent saves** in `App::edit_task` (`update_task_from`).
2. **Expose task History restoration** with a targeted panel button; the core already implements it.
3. **Fix blocked/overdue chip colors on glass cards** with more-specific CSS selectors.

Also port the *intent* of the panel focus fix (`focus_child`), but do not copy Rattleboard's
`typing_in_page` helper unchanged. Its documented lane-draft protection is not reliable for the
actual `gtk::Entry` used by the lane composer.

Defer the larger commit picker, full draft-conflict UI, and inline-links redesign. Do not port
Rattleboard's CLI, MCP server, JSONL store, proof system, `serve` protocol, or app identity.

## Comparison and recommendations

### 1. Field-level concurrent saves — port now

**Rattleboard behavior.** `apps/gtk/src/main.rs` changes `App::edit_task` from a full
`update_task` to `update_task_from(before, task)`. A user edit therefore changes only the fields
that editor changed, while an agent or another client can change other fields without being
overwritten. Rattleboard documents this in `docs/PORTING.md` lines 52–53.

**Target status.** The target still calls `store.update_task(task)` in `linux/src/main.rs`.
The required core method already exists in `core/src/store.rs`: it patches title, notes, type,
priority, due date, commit metadata, cycle, and module onto the latest stored task and preserves
unrelated fields. This is not a new storage or bridge feature.

**Why it is safe.** It is a one-call-site change in the OpenBoard Linux frontend. It does not
change the database, JSON format, GTK architecture, claims, or surrounding tools. It also handles
commit ID/timestamp pairing correctly through the existing core logic.

**Tests and evidence.** The core test `an_editor_saves_only_what_it_changed` in
`core/src/store.rs` already covers the exact stale-editor case: a priority changed by another
writer remains high while the stale editor saves a new title. The FFI test
`windows_commit_links_resolve_and_preserve_concurrent_edits` also covers concurrent commit edits.
For the frontend change, add or perform a two-client GTK smoke test showing that saving the panel
title does not revert an agent's priority or notes. Do not duplicate the core implementation just
to make a Linux-only test.

**Patch destination.** `linux/src/main.rs`, `App::edit_task`: use `update_task_from(before, task)`.
No core patch is needed for this item.

### 2. Restore a single task History entry — port as a small panel patch

**Rattleboard behavior.** Each eligible History row gets a back/undo button. It calls
`restore_change("t<seq>")`, which sets the value from that entry again as a *new* change; it does
not rewrite History. The reference uses an allowlist and omits creation, links, and agent entries.
Its documentation describes this as Mac parity.

**Target status.** `linux/src/panel.rs` displays History but has no restore action. The target core
already exposes `ProjectStore::restore_change`, and `core/src/restore.rs` implements task-entry
restoration with validation and new history records. The target's `App::act` already refreshes after
a successful mutation, so the extra refresh in the reference button is unnecessary.

**Scope caution.** Use an explicit task-only allowlist matching `core/src/restore.rs`; do not expose
project/entity `e<seq>` restoration in this patch. The reference's 12-field list is a useful starting
point, but this checkout also has a `deleted` task restore path. Decide deliberately whether to
include that path rather than copying the list blindly. Never offer restoration for unsupported
fields such as `created`, `links`, or agent state, and never expose a claim credential.

**Tests and evidence.** Existing core tests in `core/src/restore.rs` cover:

- restoring a losing edit as a new winning change;
- restoring lanes and labels after renames;
- restoring a task deleted on another device, including labels and History;
- project/entity restoration and invalid change IDs.

The FFI test `runs_store_methods_with_json_arguments` also checks `t<seq>` restoration. The reference
has no GTK test for the button. Add a small UI-helper test for the allowlist/sequence gate and a GTK
smoke test that clicking Restore produces the old value and a fresh History entry. Preserve the
target's existing actor/outcome display (`history_source`) and its attachment/outside-link state.

**Patch destination.** `linux/src/panel.rs` only, with a task-only helper if needed for testing.
No core patch is needed for the fork's existing OpenBoard core.

### 3. Draft and focus preservation — port the intent, not the literal helper

**Rattleboard behavior.** The reference adds a polling guard called `typing_in_page` and changes the
panel title refresh check from `has_focus()` to `focus_child()`. The latter is important for GTK:
focus belongs to the entry's internal text child, so the entry's own `has_focus()` can be false while
the user is typing.

**Target status.** The target has the same `has_focus()` issue in `linux/src/panel.rs`, and its
one-second `data_version` poll can rebuild the page and sidebar while a lane's New task entry is
being edited. `FEATURE_PARITY.md` already identifies this live-reload gap.

**Important limitation in the reference.** Its `typing_in_page` downcasts the focused widget to
`gtk::Text` and requires non-empty text. In GTK 4, `GtkEntry`, `GtkText`, and `GtkTextView` are
separate widget types. The lane composer is a `gtk::Entry`, so that helper does not protect it;
it also does not cover a `TextView`. The reference GTK app has no test for this guard. The paused
GPUI app's tests do not establish GTK behavior either.

**Smallest safe approach.**

- In the panel, use the reference's `focus_child()` guard so an external title update cannot
  overwrite an actively edited title.
- For lane drafts, implement and test a guard for the actual focused editable widget types
  (`Entry`, `Text`, and `TextView` as applicable), or preserve draft state across rebuilds. Do not
  claim full lane-draft preservation from the reference helper alone.
- Distinguish external polling from explicit user mutations. Skipping every rebuild while a field
  has focus can also suppress legitimate filter, lane, or task actions. If all refresh paths must
  preserve drafts, use explicit draft state rather than a polling-only special case.

**Tests required.** Add a GTK test with a focused lane `Entry` and a focused panel title while a
second store connection changes the task. Verify that the draft remains, that an untouched field
still follows the board, and that focus leaving allows the pending refresh. Include an empty-field
case and a notes `TextView` case. The reference's GPUI `Draft` tests are useful design evidence but
are not substitutes for these GTK tests.

**Patch destination.** `linux/src/main.rs` polling/refresh handling and `linux/src/panel.rs` title
focus handling. Treat full conflict-resolution UI as a separate, larger patch.

### 4. Blocked and overdue chips on glass cards — tiny CSS fix

**Rattleboard behavior.** It adds selectors such as
`.ob-glass .ob-card .ob-chip.ob-overdue` and `.ob-glass .ob-card .ob-chip.ob-blocked`, so the
semantic red/orange colors win over the glass card's light foreground rule.

**Target status.** The target already has blocked chips in `linux/src/pages.rs`, but its glass rule
in `linux/src/style.css` sets a light chip foreground with greater specificity than the existing
`.ob-chip.ob-blocked` and `.ob-chip.ob-overdue` rules. The reference's selector fix applies directly
to the target's class names.

**Tests required.** Check both glass and solid cards, in light and dark appearance, with overdue,
dependency-blocked, and agent-blocked chips. A screenshot or GTK style test is needed; the existing
stylesheet test only checks that named colors are defined and cannot catch this cascade error.

**Patch destination.** `linux/src/style.css` only. Do not add Rattleboard's `.ob-critical` class unless
an inline-links patch actually uses it.

### 5. Git commit UI — valuable, but not a minimal drop-in port

**Rattleboard behavior.** It adds repository selection in Project Settings, task commit rows,
a newest-50 commit picker with title/hash-prefix search, manual commit IDs, a read-only commit
Details view, copy/unlink actions, GitHub opening, and Ctrl+Alt+O/C shortcuts. Its helper test covers
title/prefix matching and ID validation; its Rattle core tests cover recent commits, commit linking,
and rejection of invalid objects/IDs.

**Target status.** The target core already has repository paths, commit resolution, commit details,
and commit metadata preservation. Existing tests include:

- `resolves_only_commit_objects_and_preserves_committer_offset`;
- `local_details_and_github_links_use_the_resolved_commit`;
- `windows_commit_links_resolve_and_preserve_concurrent_edits`.

However, this checkout has **no `recent_commits`/`RecentCommit` API**. Rattleboard's adapter
comment explicitly says OpenBoard does not have that API. Thus the newest-50 picker cannot be copied
without a new core capability and corresponding model/store/binding work. Also, Rattleboard
normalizes Git's UTC `Z` timestamp to `+00:00`; this checkout's commit validator accepts numeric
offsets but not `Z`. That is a core compatibility decision, not something to copy into GTK code.

**Recommended scope.**

- A manual-ID-only commit panel/repository dialog can be a later Linux UI patch using the existing
  `resolve_commit`, `commit_details`, `update_task_from`, and repository settings APIs. Use the
  existing Mac/Windows behavior as the design reference where possible.
- The recent-50 picker requires a separate core design and tests, including current-branch behavior,
  empty repositories, invalid paths, timestamp offsets, and export compatibility.
- Do not add Rattleboard's `apps/openboard-core` adapter, `rattleboard serve`, or JSONL persistence.

**Patch destination for a later fork change.** `linux/src/commits.rs`, targeted `dialogs.rs` and
`panel.rs` changes, plus `ui.rs`/`style.css` only if the UI is approved. A recent-picker implementation
also needs core work. Keep repository paths machine-local and excluded from exports.

### 6. Links and blocked marks — mostly already present; do not copy the reference file

Rattleboard's `links.rs` adds an inline panel section, relation badges, evidence launching, and a
blocked chip. The target already has:

- `linux/src/dialogs/links.rs` for blocks/relates/evidence, relation direction, archived-target
  handling, add/remove, and a test of duplicate/cycle/error behavior;
- core link validation for self-links, duplicates, and blocking cycles;
- blocked chips on cards and list rows;
- outside-link display and strict HTTP(S) validation in `linux/src/panel.rs`.

Therefore, do not replace these with Rattleboard's older inline implementation. If inline links or
launchable evidence are desired, make that a separate UX decision and reuse the target's validation
and archived-item behavior. The reference's evidence parser is different and should not be adopted
without the same security and tests as the target's `web_url` checks.

### 7. GPUI draft conflict model — later design reference only

The paused `apps/desktop` experiment has a `Draft` state machine and tests for untouched text,
saves in flight, two-version conflicts, and refused saves. Its integration test
`typing_is_saved_and_an_agents_change_isnt_lost` describes “keep mine”/“use theirs” behavior.

This is a useful specification for a future GTK autosave/conflict feature, but it is not a small
port: the GTK app currently saves on Return/focus leave and uses synchronous core calls. Adding
asynchronous saves, cancellation, conflict UI, and close-time saving needs its own design and GTK
integration tests. Do not port the paused GPUI application or treat its tests as GTK coverage.

## Do not port older behavior or surrounding systems

- Keep OpenBoard names, application ID, settings/cache/data paths, `OPENBOARD_STORE`, and existing
  packaging. Rattleboard's renames are intentional side-by-side installation behavior, not
  improvements for this fork.
- Do not revert newer target work: swimlanes and row-aware drag payloads, attachments, outside
  links, connectors, backup settings, retryable startup errors, window restoration, Markdown code
  highlighting, and the current history actor/outcome display are all newer than the reference.
- Do not restore Rattleboard's older keyboard-move-to-end behavior. The target intentionally moves
  to the top of adjacent lanes and has
  `keyboard_moves_target_the_top_of_adjacent_lanes_and_stop_at_the_edges`.
- Do not copy Rattleboard's CLI, MCP tools, JSONL store, proof system, server protocol, or a
  wholesale replacement of the OpenBoard core/GTK tools. Rattleboard is a semantic and UI reference
  only, as `blood/docs/core-interface.md` explicitly states.

## Documentation observations

- `docs/PORTING.md` is a changelog relative to OpenBoard `b682b3f`, not a current feature manifest.
  Its statements that commits and links are Mac-only, and that the core is the only difference, are
  stale relative to this checkout's later OpenBoard code.
- Its claim that lane New task typing is protected is broader than the implementation: the actual
  helper does not cover the `gtk::Entry` used there.
- `blood/docs/core-interface.md` correctly limits Rattleboard to semantics and lists GTK parity,
  Git/links, and history implementation as later/non-goal work for the initial Blood MVP. BB-22 is
  an evaluation, not authorization to implement those phases or to alter that contract.
- `FEATURE_PARITY.md` is useful for identifying gaps, but its board-card row says “no blocked chip”
  while the code and the links/commits section say the chip exists. Reconcile that row when making a
  related documentation change; do not use it as proof that the feature is absent.

## Licensing and attribution

Both projects are MIT-licensed, but the notices have different copyright holders:

- OpenBoard `LICENSE`: `Copyright (c) 2026 igorsyrbu and OpenBoard contributors`.
- Rattleboard root `LICENSE`: `Copyright (c) 2026 doflip`.
- Rattleboard `apps/gtk/LICENSE`: the OpenBoard notice, because that frontend was copied from
  OpenBoard. Rattleboard's own later commits are by doflip.

For any copied or substantial Rattleboard-derived code, conservatively include **both** the full MIT
permission notices and both copyright notices, with source URLs and commit IDs. A short attribution
comment alone is not a substitute for the MIT notice. A suitable follow-up is a new
`THIRD-PARTY-NOTICES.md` (or equivalent) containing:

- the OpenBoard notice and full MIT text, with the `igorsyrbu/openboard` source;
- the Rattleboard/doflip notice and full MIT text, with the
  `doflip/rattleboard` source and inspected commit `7400df7...`;
- a per-file note identifying OpenBoard-derived and Rattleboard-derived portions.

Keep the existing OpenBoard `LICENSE`; do not replace it with only one project's notice. If code is
independently reimplemented from behavior rather than copied, document that choice and still credit
the reference where appropriate. An upstream PR should not silently strip these notices; the
maintainer may prefer a clean-room implementation, which should be discussed before submission.

## Contribution split

| Improvement | `doflip/bloody-board` fork | Separate upstream PR to `igorsyrbu/openboard` |
| --- | --- | --- |
| Field-level concurrent saves | Small `linux/src/main.rs` patch now | Separate `Linux:` PR; reuse the existing core method |
| Task History restore | Small `linux/src/panel.rs` patch after the allowlist is decided | Separate `Linux:` PR with a UI test and parity update |
| Glass-chip CSS | Tiny `linux/src/style.css` patch | Separate visual `Linux:` PR with light/dark evidence |
| Panel focus and lane draft preservation | Panel fix can be small; lane work needs GTK tests and refresh-path design | Separate `Linux:` PR; full conflict handling is another feature PR |
| Manual-ID commit UI | Later fork follow-up using existing core APIs | Separate `Linux:` PR; use the existing OpenBoard design where possible |
| Recent-50 picker / UTC normalization | Only after a deliberate core design decision | Core design/`Core:` PR first, then Linux UI; not a drop-in port |
| Inline links or launchable evidence | Optional UX follow-up; keep the current dialog unless replaced deliberately | Separate feature PR if desired; do not copy the reference file wholesale |
| GPUI conflict/autosave model | Later design reference only | Separate upstream feature discussion and GTK integration tests |

## Smallest safe patch plan for `doflip/bloody-board`

If only one change is wanted, start with **field-level concurrent saves**: it is a one-call-site
change with an existing core regression test and no migration or tooling change.

Then keep the remaining work in small, independently reviewable patches:

| Order | Patch | Files | Verification |
| --- | --- | --- | --- |
| 1 | Use `update_task_from` for editor saves | `linux/src/main.rs` | Existing core test plus a two-client panel save check |
| 2 | Add task-only History restore | `linux/src/panel.rs` | Existing `core/src/restore.rs` tests; allowlist test and GTK click/refresh check |
| 3 | Fix semantic chip colors on glass | `linux/src/style.css` | Light/dark, glass/solid visual or GTK style check |
| 4 | Fix panel focus and, separately, lane polling/drafts | `linux/src/panel.rs`, `linux/src/main.rs` | Focused Entry/TextView tests with a second writer; test explicit actions too |
| 5 | Optional manual-ID commit UI | `linux/src/commits.rs`, targeted dialogs/panel/UI files | Existing Git/core tests plus invalid ID/path, copy/unlink, UTC, and concurrent-edit cases |
| 6 | Optional recent-commit picker or full conflict UI | core and Linux files as designed | New core API/tests for recent commits; separate GTK conflict/autosave integration tests |

When implementing any of these, update `FEATURE_PARITY.md` and shortcut/user documentation in the
same change where applicable. Do not make the Blood ABI skeleton or the initial core-interface
contract a side effect of these OpenBoard UI patches.

## Separate upstream contribution to `igorsyrbu/openboard`

The same small behaviors can be contributed to upstream as separate, clean `Linux:` pull requests
from a current `main` branch, with an issue for new features, focused tests, light/dark screenshots,
and the required parity/documentation updates. Follow `CONTRIBUTING.md`: one thing per PR and MIT
licensing.

A recent-commit picker or UTC timestamp normalization is a **core feature/compatibility change**, so
it needs its own design and likely a `Core:` PR plus any required bindings/tests before the Linux UI
PR. Full draft conflict handling should likewise be a separate feature discussion, not bundled into
the one-line merge fix. No upstream PR, push, or account switch was performed; an appropriate
GitHub account and maintainer review are still required.

## Questions for the user

1. Should the first implementation be only the low-risk set (field merge, History restore, and CSS),
   or also the GTK draft-preservation work?
2. Do you want manual-ID commit UI now, or is the recent-50 picker worth a separate core feature?
3. Is the contribution target only `doflip/bloody-board`, upstream `igorsyrbu/openboard`, or both?
   For upstream, which core changes are acceptable?
4. Do you want full “keep mine/use theirs” conflict handling later, or only prevention of accidental
   overwrites?
