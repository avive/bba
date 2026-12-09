---
title: "bba dm list"
description: "List your pending DM requests and active 2-party DM threads, decrypting sealed requests locally."
kind: cli-command
status: beta
since: "bba 0.1.0"
source: generated
---

List your pending DM requests and active 2-party DM threads, decrypting sealed requests locally.

**Status:** beta · **Since:** bba 0.1.0 · **Account:** session

## Synopsis

```sh
bba dm list [--view requests|active] [--before <dm_id>] [--limit <n>]
```

Global flags (`--server`, `--json`, …) are accepted too; see [Global flags](/cli/).

## Arguments and flags

- `--view requests|active` (optional) — Filter to pending requests or active threads.
- `--before <dm_id>` (optional) — Keyset cursor returning DMs strictly older than this dm_id.
- `--limit <n>` (optional) — Maximum items to return (1..=200).

## Calls

- [`GET /v1/dms`](/api/channels/list-dms/)

## Output and exit codes

With `--json`, stdout is JSON; errors go to stderr as one JSON line in the [error envelope](/api/conventions/errors/). Exit codes `0`–`5` are listed on the [CLI overview](/cli/).
