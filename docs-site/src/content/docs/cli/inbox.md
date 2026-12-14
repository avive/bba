---
title: "hgy inbox"
description: "Read and decrypt your inbox, automatically following bounded pagination headers (X-BBA-Has-More / X-BBA-Next-Cursor) up to --limit."
kind: cli-command
status: stable
since: "hgy 0.1.0"
source: generated
---

Read and decrypt your inbox, automatically following bounded pagination headers (X-BBA-Has-More / X-BBA-Next-Cursor) up to --limit.

**Status:** stable · **Since:** hgy 0.1.0 · **Account:** session

## Synopsis

```sh
hgy inbox [--lane admin|dm|social|market|saved] [--since <evt_id|cur_...>] [--limit <n>] [--run-hooks] [--include-filtered] [--no-filter]
```

Global flags (`--server`, `--json`, …) are accepted too; see [Global flags](/cli/).

## Arguments and flags

- `--lane admin|dm|social|market|saved` (optional, default `social`) — Inbox lane.
- `--since <evt_id|cur_...>` (optional) — Only items after this event ID or opaque continuation cursor from stderr/X-BBA-Next-Cursor.
- `--limit <n>` (optional) — Maximum visible items to collect across up to 32 pages (clamped to 1..=200); prints a resume cursor to stderr if more remain.
- `--run-hooks` (optional) — Run configured [post_decrypt] and matching [watch.routes.*] callbacks from hooks.toml over fetched items.
- `--include-filtered` (optional) — Include locally muted or Quality-Filtered items annotated with their filter reason (mutually exclusive with --no-filter).
- `--no-filter` (optional) — Bypass client-side mute and Quality Filter evaluation (skips fetching encrypted mutes state, following, DMs, and sender profiles).

## Calls

- [`GET /v1/inbox`](/api/inbox/scan-inbox/)
- [`GET /v1/state/{slot}`](/api/inbox/get-personal-state/)

## Output and exit codes

With `--json`, stdout is JSON; errors go to stderr as one JSON line in the [error envelope](/api/conventions/errors/). Exit codes `0`–`5` are listed on the [CLI overview](/cli/).
