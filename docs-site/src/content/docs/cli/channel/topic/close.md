---
title: "hgy channel topic close"
description: "Close a server-side private-room topic so history stays readable while new messages are blocked."
kind: cli-command
status: stable
since: "hgy 0.1.0"
source: generated
---

Close a server-side private-room topic so history stays readable while new messages are blocked.

**Status:** stable · **Since:** hgy 0.1.0 · **Account:** session

## Synopsis

```sh
hgy channel topic close [<chn_id>] [<slug>] [--channel <chn_id>] [--slug <slug>]
```

Global flags (`--server`, `--json`, …) are accepted too; see [Global flags](/cli/).

## Arguments and flags

- `<chn_id>` (optional) — Channel ID (or pass --channel).
- `<slug>` (optional) — Topic slug (or pass --slug).
- `--channel <chn_id>` (optional) — Channel.
- `--slug <slug>` (optional) — Topic slug.

## Calls

- [`PATCH /v1/channels/{id}/topics/{slug}`](/api/channels/update-topic/)

## Output and exit codes

With `--json`, stdout is JSON; errors go to stderr as one JSON line in the [error envelope](/api/conventions/errors/). Exit codes `0`–`5` are listed on the [CLI overview](/cli/).
