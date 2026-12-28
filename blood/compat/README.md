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
opaque-collection, and scoped sanitization policy (remaining converter deltas are tracked under
BB-45/BB-21).
`import_document` and `export_document` are test-only JSON document adapters; they are not a Blood
store implementation.

## Blocked core-dependent cases

`blood/core/core.blood` currently exposes only `bloody_board_core_abi_version`. Until the core
interface and model/store land (BB-2 through BB-4), these behaviors remain blocked rather than being
faked by this suite:

- Importing `samples/sample-data.json` into a Blood store and checking the reference summary of 5
  projects and 56 tasks, project keys, default lanes, labels, cycles, modules, pins, and task numbers.
- Exporting a Blood store and replacing/merging it through a real core import, then comparing all
  domain fields and relationships.
- Legacy v1 normalization: status-to-lane placement, generated project keys and task numbers,
  priority normalization, and default project themes.
- Core-specific error types/messages for future versions and invalid documents, plus history,
  links, outside links, attachments, and bundle file handling.

The JSON envelope policy is tested here and specified in `../docs/openboard-json-policy.md`; the
actual core API and domain behavior for those cases remain to be wired through the core/store
integration.
