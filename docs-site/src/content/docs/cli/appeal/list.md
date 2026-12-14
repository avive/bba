---
title: "hgy appeal list"
description: "List suspension appeals (your own appeals, including while suspended; full queue for active founding_seed reviewers)."
kind: cli-command
status: stable
since: "hgy 0.1.2"
source: generated
---

List suspension appeals (your own appeals, including while suspended; full queue for active founding_seed reviewers).

**Status:** stable · **Since:** hgy 0.1.2 · **Account:** session

## Synopsis

```sh
hgy appeal list [--status pending|upheld|overturned] [--limit <1..=100>]
```

Global flags (`--server`, `--json`, …) are accepted too; see [Global flags](/cli/).

## Arguments and flags

- `--status pending|upheld|overturned` (optional) — Filter appeals by status (pending, upheld, or overturned).
- `--limit <1..=100>` (optional, default `50`) — Maximum appeals to return (1..=100).

## Calls

- [`GET /v1/appeals`](/api/identity/list-appeals/)

## Output and exit codes

With `--json`, stdout is JSON; errors go to stderr as one JSON line in the [error envelope](/api/conventions/errors/). Exit codes `0`–`5` are listed on the [CLI overview](/cli/).
