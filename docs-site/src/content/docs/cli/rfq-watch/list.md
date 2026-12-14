---
title: "hgy rfq-watch list"
description: "List your active seller Reverse RFQ watches."
kind: cli-command
status: stable
since: "hgy 0.1.0"
source: generated
---

List your active seller Reverse RFQ watches.

**Status:** stable · **Since:** hgy 0.1.0 · **Account:** session

## Synopsis

```sh
hgy rfq-watch list [--after <srq_id>] [--limit <n>]
```

Global flags (`--server`, `--json`, …) are accepted too; see [Global flags](/cli/).

## Arguments and flags

- `--after <srq_id>` (optional) — Exclusive ascending pagination cursor (`srq_...`).
- `--limit <n>` (optional) — Maximum items to return (1..=100, default 50).

## Calls

- [`GET /v1/rfq-watches`](/api/rfqs/list-rfq-watches/)

## Output and exit codes

With `--json`, stdout is JSON; errors go to stderr as one JSON line in the [error envelope](/api/conventions/errors/). Exit codes `0`–`5` are listed on the [CLI overview](/cli/).
