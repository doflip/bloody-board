# Bloody Board Core Effects Contract

Inside `blood/`, domain logic is decoupled from persistence, time, git, and live event delivery using **Blood algebraic effects**. Every layer is wired once at startup (in `blood/server` / `blood/cli`), following the single-wiring pattern in `gen-soft-assets`.

## Effects

### 1. `Storage` (Default: `bsqlite`)
- **Purpose**: Performance-first persistence, indexed queries, FTS/search, and transactional mutations.
- **Default Handler**: `bsqlite` (Blood-internal SQLite) with WAL mode, prepared statements, and a Blood-native schema free from OpenBoard's legacy table constraints.
- **Test Handler**: In-memory / `MemFs`-backed or `:memory:` `bsqlite` handler for fast unit tests.
- **JSON Boundary**: Blood's `std.json` (`@derive(std.Json)` + `Cursor`) encodes/decodes API payloads, MCP arguments, and import/export bundles.

### 2. `Clock`
- **Purpose**: Deterministic timestamps for created/updated dates, history entries, and claim leases.
- **Handlers**: `std.sys.Clock` in production; `std.sys.Clock.Fixed` / `Test` in unit tests.

### 3. `Git`
- **Purpose**: Optional repository inspection (recent commits, commit details for `commit_id` links).
- **Handlers**: `std.sys.Process` calling `git` in production; stubbed handler in tests.

### 4. `Live` (Event Bus)
- **Purpose**: Broadcast domain mutations (`board.changed`, `task.updated`, `claim.changed`) to connected SSE clients without coupling domain functions to HTTP.
- **Handlers**: No-op handler in CLI/unit tests; SSE broadcaster in `blood/server`.
