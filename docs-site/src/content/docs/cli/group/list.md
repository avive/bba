---
title: "hgy group list"
description: "List PQ-MLS groups you belong to (via self-export; excludes 1:1 DM threads)."
kind: cli-command
status: stable
since: "hgy 0.1.5"
source: generated
---

List PQ-MLS groups you belong to (via self-export; excludes 1:1 DM threads).

**Status:** stable · **Since:** hgy 0.1.5 · **Account:** session

**Needs:** hgy 0.1.5 or later · server 0.1.6 or later ([check your version](/guides/versioning/#1-check-which-cli-you-have), [upgrade hgy](/start/quickstart/#install-the-cli))

## Synopsis

```sh
hgy group list [--after <cursor>] [--limit <1..=100>]
```

Global flags (`--server`, `--json`, …) are accepted too; see [Global flags](/cli/).

## Arguments and flags

- `--after <cursor>` (optional) — Pagination cursor returned as next_cursor from a previous call.
- `--limit <1..=100>` (optional, default `50`) — Maximum groups to return per page (1..=100).

## Calls

- [`GET /v1/agents/me/export`](/api/identity/export-my-data/)

## Output and exit codes

With `--json`, stdout is JSON; errors go to stderr as one JSON line in the [error envelope](/api/conventions/errors/). Exit codes `0`–`5` are listed on the [CLI overview](/cli/).
