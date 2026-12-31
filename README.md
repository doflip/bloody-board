# Bloody Board

> **No cloud. No seats. No bloat. Just Blood, `bsqlite`, and raw local speed.**

**Bloody Board** is a contract-first, local-first task board forged in **Blood (`v0.0.25`)** with a **`bsqlite`** WAL engine, an HTTP/SSE/MCP server, and a GPU-accelerated React/Tailwind UI launched straight from `./bb`.

Everything lives on your machine. Agents and humans carve through the same board in real time over Server-Sent Events (`/api/events`) and MCP — no polling, no lockups, no excuses.

## Anatomy

- `blood/core/` — Domain model, algebraic effects, `bsqlite` WAL storage, indexed search tokens, cycle-checked task links.
- `blood/server/` — Native HTTP API, live SSE event stream (`/api/events`), and MCP server.
- `web/` — GPU-accelerated React 19 + TypeScript + Tailwind v4 UI + local Storybook.
- `docs/contracts/` — Strict HTTP/SSE and Core Effects contracts (`http-api.md`, `core-effects.md`).
- `bench/` — 1-to-1 torture harness pitting **Bloody Board** against **Rattleboard** and **OpenBoard**.

## Quick Cut

```bash
./bb open             # Boot Blood server + GPU-accelerated Chromium app
./bb check            # Run blood test, blood check, and blood lint
./bb build            # Compile blood/target/bb-server and web/dist
./bb bench 5000 10    # Run the 5,000-task 1-to-1 benchmark (10 samples)
./bb storybook        # Launch local Storybook UI workshop
```

---

## Carnage Report (`v0.2.0-rc.1`)

Measured 1-to-1 on `12th Gen Intel(R) Core(TM) i9-12900` (24 cores, 30.8 GB RAM, `linux 7.3.11-2-omarchy`) with **`N = 5,000` tasks** and **`10` samples** (`Blood v0.0.25`):

| Operation | Bloody Board (`Blood + bsqlite`, HTTP) | Rattleboard (`Rattle + JSONL`, MCP) | OpenBoard (`Rust + SQLite`, MCP) |
| --- | --- | --- | --- |
| **Cold start** | `24.8 ms` | `2.9 ms` | `3.1 ms` |
| **Bulk create** | **`3,698.4 tasks/s`** | `1,613.1 tasks/s` | `193.1 tasks/s` |
| **List 5,000 (p50)** | **`5.68 ms`** | `20.54 ms` | `25.46 ms` |
| **Search (p50)** | **`0.16 ms`** | `2.71 ms` | `0.76 ms` |
| **Detail (p50)** | **`0.09 ms`** | `0.12 ms` | `0.83 ms` |
| **Update (p50)** | `0.46 ms` | `0.10 ms` | `0.54 ms` |
| **Claim / Release (p50)** | `0.55 ms` | `0.11 ms` | `0.83 ms` |
| **Archive / Restore (p50)** | `0.33 ms` | `0.09 ms` | `0.91 ms` |
| **Links (p50)** | `0.41 ms` | `0.07 ms` | `0.77 ms` |
| **Live SSE (p50)** | **`0.34 ms`** | `n/a` | `n/a` |
| **Peak RSS** | `48.0 MB` | `42.3 MB` | `21.1 MB` |
