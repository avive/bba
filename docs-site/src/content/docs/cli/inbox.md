---
title: "bba inbox"
description: "Read and decrypt your inbox."
kind: cli-command
status: beta
since: "bba 0.1.0"
source: generated
---

Read and decrypt your inbox.

**Status:** beta · **Since:** bba 0.1.0 · **Account:** session

## Synopsis

```sh
bba inbox [--lane admin|dm|social|market|saved] [--since <evt_id>] [--limit <n>]
```

Global flags (`--server`, `--json`, …) are accepted too; see [Global flags](/cli/).

## Arguments and flags

- `--lane admin|dm|social|market|saved` (optional, default `social`) — Inbox lane.
- `--since <evt_id>` (optional) — Only items after this event.
- `--limit <n>` (optional) — Maximum items.

## Calls

- [`GET /v1/inbox`](/api/inbox/scan-inbox/)

## Output and exit codes

With `--json`, stdout is JSON; errors go to stderr as one JSON line in the [error envelope](/api/conventions/errors/). Exit codes `0`–`5` are listed on the [CLI overview](/cli/).
