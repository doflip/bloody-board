# OpenBoard JSON compatibility contract

These Blood tests define the portable JSON contract for the future Blood core. They use
`std.json.Value`, not an unimplemented Blood model or store. They do **not** select SQLite, JSONL,
or any other production storage format.

The reference points are:

- `samples/sample-data.json`: OpenBoard format `openboard`, version 7, with 5 projects and 56 tasks.
- `core/src/transfer.rs`: the reference importer accepts versions through 15, rejects newer versions,
  requires the `openboard` format marker, and requires `projects` and `tasks` arrays. Optional
  collections have defaults during a real import.

## Executable checks

Run from `blood/compat` (the package root). Initialize an isolated store once, then run the tests:

```sh
blood --db /tmp/opencode/blood-compat-db load .
blood --db /tmp/opencode/blood-compat-db --read-only-store test compat_tests.blood
```

The tests cover fixture import, fixture export, lossless JSON round trips, collection contents,
legacy/current/future format versions, unknown formats, malformed input, missing required
metadata/collections, and unknown extension fields. Unknown fields are preserved by the document
round trip; see `../docs/openboard-json-policy.md` for the normative version, extension,
opaque-collection, and scoped sanitization policy.
`import_document` and `export_document` are test-only JSON document adapters; they are not a Blood
store implementation.

## Domain-store compatibility coverage (BB-21)

Core domain-store compatibility tests now live in `blood/core/compat_store_tests.blood` and run
against isolated in-memory `Storage.Memory` layers via `import_json_at`/`import_json`,
`export_json_at`/`export_json`, and `export_project_json_at`/`export_project_json` (without
selecting a production storage format and without changing the GTK FFI in `blood/core/core.blood`):

- Importing `samples/sample-data.json` into a real store (`ImportSummary { projects: 5, tasks: 56 }`,
  project keys, 22 lanes, 16 labels, 3 modules, task numbers/ordering, and non-colliding post-import CRUD).
- Full-store export and single-project export -> `Replace` re-import into isolated stores with domain
  snapshot equality and `ErrorKind::NotFound` on missing projects.
- Legacy v0/v1 normalization (default lanes, status-to-lane placement, generated project keys and
  task numbers, pre-v8 `"folder"` icon, `"normal"` -> `"none"` priority, default project themes) and
  subsequent store mutations.
- Transactional `Replace` and `Merge` atomicity (rollback on error with unchanged `data_version`),
  existing-project references, project-key deduplication, live claim / pre-v9 agent / pre-v10 commit
  preservation, Done-retyped lane session clearing, task-number high-water marks, and safe `next_*_id`
  counter advancement.
- Core `ErrorKind::Import` / `ErrorKind::NotFound` contracts and opaque-collection validation
  (`cycles`, `attachments`, and duplicate-key checks across opaque collections).

## Still deferred to later domain phases

These OpenBoard features remain opaque in the transfer converter and are deferred until their domain
phases land (see `../docs/openboard-json-policy.md` Section 4 for details):

- **BB-9 (history)**: storing/replacing `history` entries with store-local `seq` and filtering
  `history` on single-project export.
- **BB-12 (links)**: storing/filtering `links` and `outside_links` on import and single-project export.
- **Later cycle/pin/attachment/bundle phases**: storing `cycles`, `pins`, and `attachments` in
  `Snapshot` (including store-only cycle resolution on merge, drop/clash/MIME-fill rules, and
  portable bundle directory handling).
