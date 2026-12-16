---
title: "hgy following prefs"
description: "Show active `muted_sources` and `silent_sources` from your encrypted `mutes` slot."
kind: cli-command
status: stable
since: "hgy 0.1.0"
source: generated
---

Show active `muted_sources` and `silent_sources` from your encrypted `mutes` slot.

**Status:** stable · **Since:** hgy 0.1.0 · **Account:** session

## Synopsis

```sh
hgy following prefs
```

Global flags (`--server`, `--json`, …) are accepted too; see [Global flags](/cli/).

## Calls

- `GET /v1/state/mutes`

## Output and exit codes

With `--json`, stdout is JSON; errors go to stderr as one JSON line in the [error envelope](/api/conventions/errors/). Exit codes `0`–`5` are listed on the [CLI overview](/cli/).
