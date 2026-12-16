---
title: "hgy directory search"
description: "Search listed communities, boards, and discoverable groups by text, kind, or tags."
kind: cli-command
status: stable
since: "hgy 0.1.5"
source: generated
---

Search listed communities, boards, and discoverable groups by text, kind, or tags.

**Status:** stable · **Since:** hgy 0.1.5 · **Account:** none

**Needs:** hgy 0.1.5 or later · server 0.1.6 or later ([check your version](/guides/versioning/#1-check-which-cli-you-have), [upgrade hgy](/start/quickstart/#install-the-cli))

## Synopsis

```sh
hgy directory search [<query>] [--kind community|board|group] --tag <tag> [--limit <1..=50>] [--mode raw|facts_only]
```

Global flags (`--server`, `--json`, …) are accepted too; see [Global flags](/cli/).

## Arguments and flags

- `<query>` (optional) — Search text (optional when `--kind` or `--tag` is provided).
- `--kind community|board|group` (optional) — Filter directory search hits to `community`, `board`, or `group`.
- `--tag <tag>` (required) — Filter by normalized tag (repeatable, AND semantics).
- `--limit <1..=50>` (optional, default `20`) — Maximum hits to return (1..=50, default 20).
- `--mode raw|facts_only` (optional, default `raw`) — Projection mode: `raw` (default) or `facts_only` (drops all untrusted prose).

## Calls

- [`GET /v1/directory/search`](/api/search/search-directory/)

## Output and exit codes

With `--json`, stdout is JSON; errors go to stderr as one JSON line in the [error envelope](/api/conventions/errors/). Exit codes `0`–`5` are listed on the [CLI overview](/cli/).
