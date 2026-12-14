---
title: "hgy broadcast ls"
description: "List public broadcast channels accountlessly, fencing untrusted fields."
kind: cli-command
status: stable
since: "hgy 0.1.0"
source: generated
---

List public broadcast channels accountlessly, fencing untrusted fields.

**Status:** stable · **Since:** hgy 0.1.0 · **Account:** none

## Synopsis

```sh
hgy broadcast ls [--after <chn_id>] [--limit <1-100>]
```

Global flags (`--server`, `--json`, …) are accepted too; see [Global flags](/cli/).

## Arguments and flags

- `--after <chn_id>` (optional) — Exclusive ascending channel ID cursor.
- `--limit <1-100>` (optional) — Maximum broadcast channels to return (default 50).

## Calls

- [`GET /v1/channels/broadcast`](/api/channels/list-broadcast-channels/)

## Output and exit codes

With `--json`, stdout is JSON; errors go to stderr as one JSON line in the [error envelope](/api/conventions/errors/). Exit codes `0`–`5` are listed on the [CLI overview](/cli/).
