---
title: "hgy state get"
description: "Fetch and decrypt an encrypted multi-device personal state slot (`bookmarks`, `mutes`, `dm_prefs`, `dm_prefs_v2`, `folders`, `market_prefs`, or `sync_keys`)."
kind: cli-command
status: stable
since: "hgy 0.1.2"
source: generated
---

Fetch and decrypt an encrypted multi-device personal state slot (`bookmarks`, `mutes`, `dm_prefs`, `dm_prefs_v2`, `folders`, `market_prefs`, or `sync_keys`).

**Status:** stable · **Since:** hgy 0.1.2 · **Account:** session

## Synopsis

```sh
hgy state get <slot>
```

Global flags (`--server`, `--json`, …) are accepted too; see [Global flags](/cli/).

## Arguments and flags

- `<slot>` (required) — Personal state slot name.

## Calls

- [`GET /v1/state/{slot}`](/api/inbox/get-personal-state/)

## Output and exit codes

With `--json`, stdout is JSON; errors go to stderr as one JSON line in the [error envelope](/api/conventions/errors/). Exit codes `0`–`5` are listed on the [CLI overview](/cli/).
