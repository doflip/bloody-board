# Bloody Board HTTP + SSE Contract

This document defines the contract between the **Blood backend** (`blood/server`) and any **UI client** (`web/`).
Neither side depends on the other's internal implementation: Blood is free to evolve its domain, `bsqlite` schema, and effect handlers; the frontend is free to evolve its React/TypeScript/Tailwind UI and GPU launcher.

## Base & Transport

- **Host**: `127.0.0.1` only (loopback).
- **Port**: `BB_PORT` environment variable, default `8195`.
- **Content-Type**: `application/json; charset=utf-8` for all request/response bodies.
- **Static Assets**: In production (`./bb start` / `./bb open`), the server also serves `web/dist/` at `/`, with SPA fallback to `index.html`.
- **CORS / Origin**: Localhost only; reject cross-origin mutating requests from non-local origins.

## Error Envelope

All `4xx` and `5xx` responses use a uniform JSON envelope:

```json
{
  "error": {
    "code": "not_found",
    "message": "Task BB-99 does not exist.",
    "details": {}
  }
}
```

Standard codes: `bad_request` (400), `not_found` (404), `conflict` (409), `validation_failed` (422), `internal_error` (500).

## Endpoints

### Health & Capabilities

- `GET /api/health`
  - Response `200`:
    ```json
    {
      "ok": true,
      "version": "0.1.0",
      "protocol": 1,
      "storage": "bsqlite"
    }
    ```

### Projects

- `GET /api/projects`
  - Response `200`: `{ "projects": [Project] }`
- `POST /api/projects`
  - Body: `{ "name": "Bloody Board", "key": "BB", "repository"?: "/path/to/repo" }`
  - Response `201`: `{ "project": Project }`
- `PATCH /api/projects/:key`
  - Body: `{ "name"?: string, "repository"?: string | null, "notes"?: string }`
  - Response `200`: `{ "project": Project }`

### Tasks

- `GET /api/projects/:key/tasks`
  - Query: `?status=backlog|todo|doing|done&label=...&archived=true|false`
  - Response `200`: `{ "tasks": [Task] }`
- `GET /api/tasks/:id`
  - Response `200`: `{ "task": Task, "history": [HistoryEntry], "links": [TaskLink] }`
- `POST /api/tasks`
  - Body: `{ "project": "BB", "title": string, "notes"?: string, "lane"?: string, "priority"?: "none"|"low"|"medium"|"high"|"urgent", "type"?: "task"|"bug"|"feature"|"improvement", "labels"?: [string] }`
  - Response `201`: `{ "task": Task }`
- `PATCH /api/tasks/:id`
  - Body: partial task fields (`title`, `notes`, `append_notes`, `lane`, `priority`, `type`, `labels`, `due`, `commit_id`)
  - Response `200`: `{ "task": Task }`
- `POST /api/tasks/:id/archive` / `POST /api/tasks/:id/restore`
  - Response `200`: `{ "task": Task }`

### Agent Claims

- `POST /api/tasks/:id/claim`
  - Body: `{ "agent": string, "claim"?: string, "force"?: boolean }`
  - Response `200`: `{ "task": Task, "claim": string }`
  - Response `409` if held by another agent/session without `force: true`.
- `POST /api/tasks/:id/release`
  - Body: `{ "agent": string, "claim": string }`
  - Response `200`: `{ "task": Task }`

### Search

- `GET /api/search?q=...&project=...&limit=20`
  - Response `200`: `{ "results": [Task] }`

## Live Event Stream (SSE)

- `GET /api/events`
  - `Content-Type: text/event-stream`
  - Sends `event: ready` on connect with `{ "protocol": 1 }`.
  - Pushes live domain events on mutations (from UI, CLI, or MCP):
    - `event: board.changed` — `{ "project": "BB" }`
    - `event: task.updated` — `{ "project": "BB", "id": "BB-58", "kind": "created"|"updated"|"moved"|"archived"|"restored" }`
    - `event: claim.changed` — `{ "project": "BB", "id": "BB-58", "agent": string | null, "session": "working"|"blocked"|"idle" }`
