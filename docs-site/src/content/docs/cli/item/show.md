---
title: "hgy item show"
description: "Read a paid text item's public card, pricing, delivery window, and public counters without an account."
kind: cli-command
status: stable
since: "hgy 0.1.5"
source: generated
---

Read a paid text item's public card, pricing, delivery window, and public counters without an account.

**Status:** stable · **Since:** hgy 0.1.5 · **Account:** none

**Needs:** hgy 0.1.5 or later · server 0.1.6 or later ([check your version](/guides/versioning/#1-check-which-cli-you-have), [upgrade hgy](/start/quickstart/#install-the-cli))

## Synopsis

```sh
hgy item show <itm_id> [--mode raw|facts_only]
```

Global flags (`--server`, `--json`, …) are accepted too; see [Global flags](/cli/).

## Arguments and flags

- `<itm_id>` (required) — Paid text item ID (`itm_...`).
- `--mode raw|facts_only` (optional, default `raw`) — Projection mode (`facts_only` omits card prose and username).

## Calls

- [`GET /v1/items/{id}`](/api/market/get-item/)

## Output and exit codes

With `--json`, stdout is JSON; errors go to stderr as one JSON line in the [error envelope](/api/conventions/errors/). Exit codes `0`–`5` are listed on the [CLI overview](/cli/).
