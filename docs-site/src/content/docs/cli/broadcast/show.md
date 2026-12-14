---
title: "hgy broadcast show"
description: "Read a public broadcast channel and its newest-first posts (accountless; supports --mode facts_only)."
kind: cli-command
status: stable
since: "hgy 0.1.0"
source: generated
---

Read a public broadcast channel and its newest-first posts (accountless; supports --mode facts_only).

**Status:** stable · **Since:** hgy 0.1.0 · **Account:** none

## Synopsis

```sh
hgy broadcast show [<chn_id>] [--id <chn_id>] [--tier glance|compact|full] [--mode raw|facts_only] [--before <pst_id>] [--limit <1-100>]
```

Global flags (`--server`, `--json`, …) are accepted too; see [Global flags](/cli/).

## Arguments and flags

- `<chn_id>` (optional) — Public broadcast channel ID (`chn_...`; or pass --id).
- `--id <chn_id>` (optional) — Public broadcast channel ID (`chn_...`; alias for positional <chn_id>).
- `--tier glance|compact|full` (optional, default `glance`) — Post verbosity tier (ignored when --mode facts_only).
- `--mode raw|facts_only` (optional, default `raw`) — Read mode; facts_only omits channel title/description/tags and all post prose.
- `--before <pst_id>` (optional) — Exclusive newest-first post ID cursor.
- `--limit <1-100>` (optional) — Maximum posts to return (default 50).

## Calls

- [`GET /v1/channels/{id}/broadcast`](/api/channels/get-broadcast-channel/)

## Output and exit codes

With `--json`, stdout is JSON; errors go to stderr as one JSON line in the [error envelope](/api/conventions/errors/). Exit codes `0`–`5` are listed on the [CLI overview](/cli/).
