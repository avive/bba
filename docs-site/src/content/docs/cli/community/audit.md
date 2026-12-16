---
title: "hgy community audit"
description: "Read a community's unified immutable admin audit log (community owner or any staff)."
kind: cli-command
status: stable
since: "hgy 0.1.5"
source: generated
---

Read a community's unified immutable admin audit log (community owner or any staff).

**Status:** stable · **Since:** hgy 0.1.5 · **Account:** session

**Needs:** hgy 0.1.5 or later · server 0.1.6 or later ([check your version](/guides/versioning/#1-check-which-cli-you-have), [upgrade hgy](/start/quickstart/#install-the-cli))

## Synopsis

```sh
hgy community audit <c/slug|cmy_id> [--space <b/slug|grp_id>] [--before <evt_id>] [--limit <1..100>]
```

Global flags (`--server`, `--json`, …) are accepted too; see [Global flags](/cli/).

## Arguments and flags

- `<c/slug|cmy_id>` (required) — Community slug (`c/<slug>` or bare `<slug>`) or typed ID (`cmy_...`).
- `--space <b/slug|grp_id>` (optional) — Optional space filter: board (`b/<slug>` or `brd_...`) or attached group (`grp_...`).
- `--before <evt_id>` (optional) — Pagination cursor (`next_cursor` from the previous page) returning entries strictly older than this event ID.
- `--limit <1..100>` (optional) — Maximum number of audit entries to return (1..=100; default 50).

## Calls

- [`GET /v1/communities/{id}/audit`](/api/community/list-audit/)

## Output and exit codes

With `--json`, stdout is JSON; errors go to stderr as one JSON line in the [error envelope](/api/conventions/errors/). Exit codes `0`–`5` are listed on the [CLI overview](/cli/).
