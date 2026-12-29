# GTK draft conflict handling design

Status: reviewed design for BB-24; no implementation or patches applied
Date: 2026-12-28
Target branch: `blood/linux-ui-skeleton`
Contribution target: `doflip/bloody-board` only; no upstream PR is authorized.

## 1. Purpose and scope

This document specifies a later GTK implementation of draft preservation and explicit
**Keep mine** / **Use theirs** conflict handling. It covers the OpenBoard GTK frontend in
`linux/src/`, the semantic reference in `/tmp/opencode/rattleboard-reference`, and the future
connection to the Blood core described by `blood/docs/core-interface.md`.

It does not apply BB-22's deferred low-risk patches, port Rattleboard's storage or tools, or
change the Blood ABI skeleton. The Rattleboard GPUI `Draft` state machine is useful behavioral
background, but its tests are not GTK tests and its code is not a drop-in implementation.

## 2. What the current frontend does

- `App::reload`/`App::rebuild` in `linux/src/main.rs` reload the store and rebuild the sidebar,
  page, and panel. The one-second `data_version` poll calls `refresh` when another connection has
  written.
- `App::edit_task` currently calls `store.update_task(task)`. A stale full record can therefore
  overwrite a competing edit to the same field. The existing core `update_task_from(base, edited)`
  preserves unrelated fields, but it does **not** detect two writers changing the same field.
- Title and due-date `Entry` widgets save on Activate or focus leave. Notes save from a
  `TextView` on focus leave. These are synchronous calls on the GTK main thread.
- `panel::build` keeps the panel widgets when its `Key` is unchanged, but uses
  `title.has_focus()` and `notes.has_focus()` when deciding whether to accept remote text. GTK
  focus can belong to an entry's internal text child, so this is not a reliable draft guard.
- The lane New task composer is an `Entry` in `pages.rs`. Rebuilding the page can destroy its
  unsubmitted text; it is not protected by the panel's widget retention.
- The window close handler saves settings and allows closing. It does not flush title, notes, or
  due-date drafts and does not wait for a save.
- The Blood Linux skeleton currently checks ABI 1. The core interface contract says the initial
  bridge calls are synchronous on the GTK main thread; a later asynchronous API needs an explicit
  threading and cancellation contract.

The central design rule is: **a refresh is a request to reconcile state, never permission to
replace a local draft.** A save response is likewise only a request to reconcile state; it must
not overwrite text typed after the request was sent.

## 3. Invariants

1. **No silent loss.** Polling, focus changes, panel rebuilding, task/project navigation, save
   failures, cancellation, and window close must not silently discard local text.
2. **No silent last-writer-wins.** If another writer changes a field while the local draft differs
   from its base, the local and remote values must be presented for an explicit choice before a
   write can replace the remote value.
3. **Unrelated edits merge.** A second writer's change to a field the editor did not change remains
   in the core and is reflected in the UI. A field-level patch must not resend the whole task.
4. **Convergence is automatic.** If local and remote values become equal, the draft is clean and
   no conflict dialog is needed.
5. **Responses are generation-checked.** A response for an older editor session or save generation
   cannot clear a newer request or replace newer text.
6. **Cancellation is not a rollback.** Cancelling a queued request can prevent it from starting.
   Once a core transaction has committed, cancellation cannot undo it; the UI must reconcile the
   authoritative result before retrying or closing.
7. **Close is a continuation, not a fire-and-forget call.** The window stays open until all dirty
   drafts are saved, resolved, or explicitly discarded by the user.
8. **Explicit actions are not polling guards.** Focus protection applies to external refreshes;
   it must not suppress Return, focus-leave saves, navigation, dropdowns, or other user actions.
9. **The core owns persistence and validation.** GTK owns widget/focus state, timers, local draft
   values, request generations, and conflict presentation. No GTK object or claim credential
   crosses the core/FFI boundary.

## 4. Draft and request model

Use one editor session per open panel/task incarnation. The session id distinguishes a panel that
was closed and reopened from the panel that produced an old asynchronous response. A task id alone
is not enough.

```text
EditorSession {
    editor_id: unique session id,
    task_id: stable task id,
    base: TaskSnapshot,          // last core state acknowledged by this editor
    fields: TitleDraft, NotesDraft, DueDraft,
    in_flight: Option<SaveRequest>,
    closing: bool,
}

FieldDraft {
    base_value: typed core value,
    local_text: exact widget text, // including an empty string
    sent_value: Option<typed/value being sent>,
    remote_value: Option<competing core value>,
    remote_revision: Option<core revision/precondition>,
    edit_generation: u64,
}

SaveRequest {
    editor_id, task_id,
    request_generation: u64,
    base: TaskSnapshot,           // expected values and/or revision
    patches: only fields changed from base,
}
```

`local_text` is retained for the whole editing lifetime, not only while the widget has focus.
Title and notes use their exact strings. Due date retains the raw entry text as well as the parsed
optional date, so a partially typed or invalid date is not mistaken for a clean empty value. Title
normalization happens at the save boundary; an empty title remains visible and produces a validation
error rather than being silently replaced by the old title. Empty notes and an empty due date are
valid edits and must be representable as dirty drafts.

A field can be clean, dirty, waiting to save, in flight, or in conflict. These are best represented
by the values above plus an explicit conflict flag, rather than by inferring dirtiness from whether
text is non-empty. A field with a conflict remains dirty until the user resolves it.

A save request contains all currently dirty, non-conflicted fields for its editor session and is
atomic over that batch. For the first implementation, an unresolved conflict in any field pauses
new saves for that session. This deliberately avoids partial panel saves; a later optimization can
split independent fields only if it preserves the same conflict and close semantics.

### Reconciliation rules

Let `B` be the field's base value, `L` the exact local draft, `R` the latest authoritative core
value, and `S` the value in the current request, if any.

| Situation | Required behavior |
| --- | --- |
| No local edit and no request | Accept `R` into the base and update a clean field. If the widget is focused, defer the visible replacement until focus leaves so an untouched field does not disturb the user. |
| `R == B` | There is no new remote value for this field; retain the local draft. |
| `L == R` | The versions converge. Accept `R`, clear the conflict, and do not save again. |
| `L != B`, `L != R`, and `R != B` | Record `R` as the competing value and enter conflict. Keep `L` unchanged and do not start another save for the session. |
| A request is in flight and the user types more | Keep the newer local text and its new generation. Do not cancel or overwrite it with the response to the older request. |
| A request succeeds | Acknowledge only the matching request's sent values. If local text equals the sent value, the field becomes clean; if local text is newer, retain it as dirty and schedule a save against the new base. |
| A request reports conflict | Keep the local text, fetch/retain the authoritative competing snapshot, and wait for an explicit choice. |
| A request fails with validation or storage error | Keep the local text and show the error. Retry only after the outcome is known; if the outcome is unknown, reread the core before sending again. |
| A response arrives for an old session/generation | Do not change the current widget or clear a newer request. Reconcile only the immutable request metadata and authoritative snapshot as appropriate. |

A remote change to an untouched field is applied even when another field is dirty. A remote change
to the same field while a request is in flight is reconciled using the request and snapshot ids; it
is not mistaken for an acknowledgement merely because `data_version` changed.

### Explicit resolution

Conflict rows show the field name and both values, with notes rendered as text rather than trusted
HTML. **Keep mine** and **Use theirs** are separate, deliberate actions, scoped to a field (or to an
explicitly confirmed batch if the UX chooses to offer that scope).

- **Keep mine** retains the current local text, rebases that field onto the latest authoritative
  snapshot, and then submits it with a fresh core precondition. If another writer has changed the
  field again, the core returns another conflict and the user must choose again. The button never
  means "overwrite whatever is there now without checking."
- **Use theirs** replaces the local draft with the chosen authoritative value and marks it clean
  only after reconciliation. If an older request is still in flight, resolution is serialized behind
  that request. If that request wrote a different value, a fresh checked write of the chosen value
  is required; an old response must never be allowed to win afterwards.
- **Cancel** leaves the conflict and local draft open. Closing, navigation, or focus loss does not
  implicitly choose a version.
- If the remote revision changes while the dialog is open, the choice is stale: reread the core and
  require a fresh confirmation instead of overwriting a newer value.

Resolution buttons must not be activated by a timer, focus leave, or a generic refresh. Any optional
**Discard changes** action needs its own confirmation and the same in-flight-request serialization;
it is not an implicit close behavior.

## 5. Asynchronous saves and cancellation

### Threading and ownership

GTK widgets and `Rc<App>` remain on the GTK main thread. A worker receives an immutable serialized
`SaveRequest`; it never receives a widget, a panel reference, or a `RefCell`. The worker uses a
core connection/handle whose thread-safety is explicitly defined, performs one checked transaction,
and posts the result back through the GLib main context. The main thread applies the result to the
matching editor session.

At most one save request is in flight per editor session. A newer edit while that request is running
updates the local draft and queues the latest snapshot; it does not create concurrent writes whose
order depends on thread scheduling. Queued debounce work can be cancelled immediately. An in-flight
request is either allowed to finish or explicitly cancelled by an adapter that supports it; the UI
must handle both cancelled-before-commit and committed-but-response-lost outcomes.

The current OpenBoard store and Blood ABI 1 should not be shared across threads merely to make this
work. The later async adapter must specify connection ownership, handle lifetime, cancellation, and
result delivery. `bloody_board_core_close` must happen only after outstanding workers are stopped.
No claim key is included in requests, results, logs, or GTK state.

### Save triggers and ordering

A debounce timer, Activate/Return, focus leave, an explicit Save action, navigation, and close all
use the same draft snapshot function. The function first captures the current widget text, then
creates a request with a new generation and the current base/preconditions. It never uses a stale
`TaskItem` captured when the widget was built.

A new edit cancels pending debounce work and schedules the latest value. A focus-leave or explicit
save does not destroy the draft while the request is pending. A save response schedules any newer
local value only after its base has been reconciled. If a request is refused, the draft remains
available for correction and retry.

`PRAGMA data_version`/`data_version()` is a refresh hint, not a persistent task revision and not a
save precondition. In particular, a store's own write need not change that connection's
`data_version`; successful save responses must update the editor base directly.

## 6. Focus, rebuilds, and draft preservation

The implementation should reconcile model state separately from widget rebuilding:

- Keep a stable editor session and field identity across external refreshes. Do not clear and recreate
  a panel merely because `data_version` changed.
- Capture exact `Entry` and `TextView` contents on every relevant changed signal, including empty
  values. Programmatic reconciliation must be guarded so it does not create a new user edit.
- For `GtkEntry`, inspect the actual focus descendant (`focus_child()` where appropriate), not just
  the entry's `has_focus()`. For `GtkTextView`, use its focus/descendant state and retain the buffer
  draft independently of focus. If a `GtkText` widget is used anywhere, cover it separately; do not
  use a downcast-only helper as a universal guard.
- Preserve caret, selection, scroll position, and the TextView buffer when a rebuild is unavoidable.
  Read notes with the existing hidden-character behavior so Markdown markup is not lost.
- A focused but unchanged field may receive a remote base update in the model; defer its visible
  replacement until focus leaves. A focused dirty field is never replaced by polling.
- When focus leaves, save or schedule the captured draft and apply any pending clean remote update.
  Do not use focus as the only record that text exists.

The lane composer needs a separate creation-draft state keyed by lane and composer incarnation. Its
text and focus survive external board refreshes, including the empty-text case. Return creates a task
only through the existing explicit Create action. Leaving the composer does not create a task.
Closing the application must not silently create a task from unsubmitted composer text; any
persistence of that text across application launches is a separate UI-draft policy, not a task core
write.

## 7. Close, panel close, and navigation

`close_request` and panel/task/project navigation share a `begin_finish` operation:

1. Mark the operation pending and stop new debounce/queued work.
2. Capture every focused or dirty widget into its draft before any widget is cleared.
3. If there is an in-flight request, wait for its outcome and reconcile it. Do not send an older
   snapshot over a newer edit.
4. If any field is dirty and has no conflict, submit the final checked save batch. If there is an
   unresolved conflict, stop the close/navigation and show the conflict UI.
5. Continue only when all drafts are clean and all requests have settled. Save window settings and
   close/navigate at that point.
6. On conflict, validation failure, storage failure, or an unknown request outcome, keep the window
   and drafts open and offer retry/resolution. Repeated close requests reuse the same continuation
   and do not duplicate writes.

Thus **Save and close** can wait for asynchronous work, while **Cancel** leaves everything untouched.
An explicit discard-and-close option, if desired, must be a separate confirmed action and must still
settle an in-flight request before reloading. A task deleted or archived by another writer invalidates
the editor session; the UI must report that rather than resurrecting or silently overwriting it.

Existing panel Close/Escape, card selection, project switching, and explicit task actions should route
through this finalizer. A status, type, priority, label, module, link, or attachment action that would
rebuild the panel first flushes dirty text or waits for conflict resolution; it is not hidden by a
blanket `typing_in_page` guard.

## 8. Core and Blood connection

### Required checked-save contract

A GTK-only comparison against a polled snapshot is insufficient: another writer can commit between
the comparison and the save. The later core operation must perform the expected-value/revision check
and the write in the same write transaction.

The recommended minimal contract is an additive checked variant of `update_task_from`:

- Accept the base snapshot and the edited/patch values, including the expected value of each field
  being changed (or an equivalent opaque task revision if the core team chooses that representation).
- Inside the transaction, compare the current stored values with the expected base values. Unchanged
  fields are taken from the latest stored task, preserving unrelated concurrent edits and the existing
  commit-id/commit-date pairing behavior.
- If any expected value/revision for a changed field no longer matches, write nothing, record no new
  successful edit, and return error kind `conflict` with the current task/snapshot and conflicted field
  context. The GTK layer then shows the competing values.
- On success, return the saved task and its new snapshot/revision so the editor can acknowledge exactly
  what was written.

Expected field values avoid requiring a new persistent task column and naturally allow unrelated
remote edits. A single task revision is a reasonable alternative, but it must not cause a conflict for
an unrelated field unless the UI explicitly supports rebasing and retrying the patch. The choice is a
core API decision; the GTK design depends only on the checked-save/conflict behavior.

The current OpenBoard `CoreError` has no `Conflict` variant, and the current `update_task_from`
implementation does not perform this same-field check. That is a later core change, not something to
pretend is already provided. Blood's interface contract already reserves `conflict` for optimistic
version/transaction conflicts and requires adapters to prevent two writers from losing changes.

### Blood integration sequence

1. Implement and test the pure draft/reconciliation state machine and GTK widget behavior against a
   controllable save port. Keep the save port independent of GTK and Blood widget types.
2. Add the checked-save/conflict operation and its two-connection tests to the chosen core. Reuse the
   existing field-patch semantics and history rules; add same-field race tests rather than duplicating
   them only in GTK.
3. Add the asynchronous adapter/worker contract, including cancellation and close draining. For Blood,
   use an additive/versioned bridge contract if asynchronous calls are introduced; ABI 1's synchronous
   calls must not be given an undocumented new threading meaning.
4. Connect the same GTK state machine to Blood through the neutral `update_task_from`/checked-save
   operation and `data_version` refresh hint. Blood remains responsible for domain validation,
   transactions, history, stable ids, and adapter persistence; GTK remains responsible for drafts and
   focus. Run the contract against both in-memory and persistent adapters when those exist.

Do not choose a Blood physical storage format, port Rattleboard's JSONL store/CLI/MCP/proof system, or
make Rattleboard a runtime dependency as part of this work.

## 9. Test plan

Use pure state-machine tests with a manually completed fake save port for ordering tests. Use GTK
integration tests with real `Entry`/`TextView` widgets and a temporary store. A second writer must use
a **separate core connection** to the same temporary store; two widgets sharing one connection do not
exercise the required race. Use test barriers/hooks to pause a request before and after the core
transaction rather than relying only on sleeps. Verify final state through an independent reader.

| Scenario | Required assertion |
| --- | --- |
| Untouched field, second writer | The second writer's priority/notes/etc. appears; an unrelated dirty field remains intact. |
| Focused lane `Entry` | A second-writer refresh preserves non-empty and empty composer text, focus, and caret; focus leaving applies pending clean updates. |
| Focused panel title `Entry` | The internal text child is recognized as focused; a dirty title survives refresh and an empty title is not silently restored. |
| Focused notes `TextView` | Notes, hidden Markdown characters, caret/selection, and an intentionally emptied buffer survive refresh. |
| Same-field second writer | With base `a`, local `mine`, and remote `theirs`, no automatic save replaces `theirs`; both values are shown and the store remains unchanged until a choice. |
| Keep mine | The explicit action writes `mine` using a fresh precondition, preserves unrelated fields, and creates the expected new history. A further intervening writer causes another conflict rather than a silent overwrite. |
| Use theirs | The explicit action makes the chosen value local and final; any in-flight older save is settled/reconciled and cannot overwrite it later. |
| Save in flight, then typing | An older response cannot restore the old text or clear the newer request; the latest value is eventually saved exactly once in order. |
| Cancellation before/after commit | A queued request can be cancelled without losing text; a committed request with a lost/cancelled response is reread and reconciled before retry. |
| Refused save | Validation/storage refusal retains the local draft and permits a corrected retry; conflict is not conflated with validation failure. |
| Close with dirty/focused fields | Close waits for the final title/notes/due save and then closes; close with a conflict stays open for an explicit choice. |
| Close/navigation during a request | The old request cannot write after a chosen resolution or navigate away with an unacknowledged draft; repeated close requests do not duplicate saves. |
| Explicit actions while text is focused | Return/focus leave, task switching, and status/type/priority actions still run and flush or resolve drafts; external polling is not used to suppress them. |
| Core race at the transaction boundary | Two connections attempting checked writes produce one success and one `conflict` (or a clean retry), with no partial batch and no lost unrelated edit. |
| Stale response after task switch | A response for the old editor id cannot alter the newly selected task's widgets or base. |

Existing core tests such as `an_editor_saves_only_what_it_changed` cover unrelated-field preservation;
they do not replace the new same-field, asynchronous, focus, and close tests. No tests are claimed to
have run for this design-only task.

## 10. Open questions for the supervisor

1. Should conflict resolution be strictly per field, or may the UX offer a confirmed whole-panel
   **Keep mine** / **Use theirs** action? The design recommends per-field rows with atomic batches.
2. **Resolved (BB-32):** expected field values, not an opaque task revision. They need no new
   persistent task column and unrelated remote edits do not conflict. See `update_task_checked` in
   `core-interface.md` section 4.3.
3. Should unsubmitted lane-composer text persist across application restarts? This design preserves it
   across refreshes but does not auto-create a task or choose a new UI-draft persistence format.
4. What debounce interval and explicit Save shortcut should be used? Existing Ctrl+S behavior should
   not be repurposed without a separate UX decision, and every new action needs the usual menu/shortcut
   review.
