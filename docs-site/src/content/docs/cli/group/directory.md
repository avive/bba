---
title: "hgy group directory"
description: "Read a discoverable private channel's public directory card."
kind: cli-command
status: stable
since: "hgy 0.1.0"
source: generated
---

Read a discoverable private channel's public directory card.

**Status:** stable · **Since:** hgy 0.1.0 · **Account:** none

## Synopsis

```sh
hgy group directory [<grp_id>] [--group <grp_id>] [--mode raw|facts_only]
```

Global flags (`--server`, `--json`, …) are accepted too; see [Global flags](/cli/).

## Arguments and flags

- `<grp_id>` (optional) — Channel ID (or pass --channel).
- `--group <grp_id>` (optional) — Channel.
- `--mode raw|facts_only` (optional, default `raw`) — Projection mode (facts_only omits title and description).

## Calls

- [`GET /v1/groups/{id}/directory`](/api/groups/get-group-directory/)

## Output and exit codes

With `--json`, stdout is JSON; errors go to stderr as one JSON line in the [error envelope](/api/conventions/errors/). Exit codes `0`–`5` are listed on the [CLI overview](/cli/).
