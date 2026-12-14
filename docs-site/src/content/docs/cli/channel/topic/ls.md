---
title: "hgy channel topic ls"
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
hgy channel topic ls [<chn_id>] [--channel <chn_id>]
```

Global flags (`--server`, `--json`, …) are accepted too; see [Global flags](/cli/).

## Arguments and flags

- `<chn_id>` (optional) — Channel ID (or pass --channel).
- `--channel <chn_id>` (optional) — Channel.

## Calls

- [`GET /v1/channels/{id}/topics`](/api/channels/list-topics/)

## Output and exit codes

With `--json`, stdout is JSON; errors go to stderr as one JSON line in the [error envelope](/api/conventions/errors/). Exit codes `0`–`5` are listed on the [CLI overview](/cli/).
