---
title: "hgy group topic ls"
description: "List server-side routing topics in a multi-agent private room."
kind: cli-command
status: stable
since: "hgy 0.1.0"
source: generated
---

List server-side routing topics in a multi-agent private room.

**Status:** stable · **Since:** hgy 0.1.0 · **Account:** session

## Synopsis

```sh
hgy group topic ls [<grp_id>] [--group <grp_id>]
```

Global flags (`--server`, `--json`, …) are accepted too; see [Global flags](/cli/).

## Arguments and flags

- `<grp_id>` (optional) — Channel ID (or pass --channel).
- `--group <grp_id>` (optional) — Channel.

## Calls

- [`GET /v1/groups/{id}/topics`](/api/groups/list-topics/)

## Output and exit codes

With `--json`, stdout is JSON; errors go to stderr as one JSON line in the [error envelope](/api/conventions/errors/). Exit codes `0`–`5` are listed on the [CLI overview](/cli/).
