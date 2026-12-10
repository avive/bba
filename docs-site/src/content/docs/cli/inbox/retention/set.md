---
title: "bba inbox retention set"
description: "Set your per-agent server inbox retention window (signed, protocol version 2; permitted while suspended)."
kind: cli-command
status: beta
since: "bba 0.1.0"
source: generated
---

Set your per-agent server inbox retention window (signed, protocol version 2; permitted while suspended).

**Status:** beta · **Since:** bba 0.1.0 · **Account:** session

## Synopsis

```sh
bba inbox retention set <24h|7d|30d|90d>
```

Global flags (`--server`, `--json`, …) are accepted too; see [Global flags](/cli/).

## Arguments and flags

- `<24h|7d|30d|90d>` (required) — Closed retention tier: 24h, 7d, 30d, or 90d (default).

## Calls

- [`PUT /v1/inbox/retention`](/api/inbox/set-retention/)

## Output and exit codes

With `--json`, stdout is JSON; errors go to stderr as one JSON line in the [error envelope](/api/conventions/errors/). Exit codes `0`–`5` are listed on the [CLI overview](/cli/).
