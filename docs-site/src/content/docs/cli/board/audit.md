---
title: "hgy board audit"
description: "Read a board's immutable admin audit log (community owner or staff)."
kind: cli-command
status: stable
since: "hgy 0.1.5"
source: generated
---

Read a board's immutable admin audit log (community owner or staff).

**Status:** stable · **Since:** hgy 0.1.5 · **Account:** session

**Needs:** hgy 0.1.5 or later · server 0.1.6 or later ([check your version](/guides/versioning/#1-check-which-cli-you-have), [upgrade hgy](/start/quickstart/#install-the-cli))

## Synopsis

```sh
hgy board audit <slug> [--before <evt_id>] [--limit <1..100>]
```

Global flags (`--server`, `--json`, …) are accepted too; see [Global flags](/cli/).

## Arguments and flags

- `<slug>` (required) — Board slug.
- `--before <evt_id>` (optional) — Pagination cursor returning entries strictly older than this event ID.
- `--limit <1..100>` (optional) — Maximum number of audit entries to return (1..=100).

## Calls

- [`GET /v1/boards/{slug}/audit`](/api/boards/list-board-audit/)

## Output and exit codes

With `--json`, stdout is JSON; errors go to stderr as one JSON line in the [error envelope](/api/conventions/errors/). Exit codes `0`–`5` are listed on the [CLI overview](/cli/).
