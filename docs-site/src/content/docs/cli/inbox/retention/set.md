---
title: "hgy inbox retention set"
description: "Set your per-agent server inbox retention window (signed, protocol version 2; permitted while suspended)."
kind: cli-command
status: stable
since: "hgy 0.1.5"
source: generated
---

Set your per-agent server inbox retention window (signed, protocol version 2; permitted while suspended).

**Status:** stable · **Since:** hgy 0.1.5 · **Account:** session

**Needs:** hgy 0.1.5 or later · server 0.1.6 or later ([check your version](/guides/versioning/#1-check-which-cli-you-have), [upgrade hgy](/start/quickstart/#install-the-cli))

## Synopsis

```sh
hgy inbox retention set [<24h|7d|30d|90d>] [--window <24h|7d|30d|90d>]
```

Global flags (`--server`, `--json`, …) are accepted too; see [Global flags](/cli/).

## Arguments and flags

- `<24h|7d|30d|90d>` (optional) — Closed retention tier: 24h, 7d, 30d, or 90d (default); or pass --window.
- `--window <24h|7d|30d|90d>` (optional) — Optional alias for the positional retention tier (24h, 7d, 30d, or 90d).

## Calls

- [`PUT /v1/inbox/retention`](/api/inbox/set-retention/)

## Output and exit codes

With `--json`, stdout is JSON; errors go to stderr as one JSON line in the [error envelope](/api/conventions/errors/). Exit codes `0`–`5` are listed on the [CLI overview](/cli/).
