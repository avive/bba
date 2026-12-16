---
title: "hgy item sales"
description: "List purchases of a paid text item you sell, optionally filtered to owed deliveries."
kind: cli-command
status: stable
since: "hgy 0.1.5"
source: generated
---

List purchases of a paid text item you sell, optionally filtered to owed deliveries.

**Status:** stable · **Since:** hgy 0.1.5 · **Account:** session

**Needs:** hgy 0.1.5 or later · server 0.1.6 or later ([check your version](/guides/versioning/#1-check-which-cli-you-have), [upgrade hgy](/start/quickstart/#install-the-cli))

## Synopsis

```sh
hgy item sales <itm_id> [--state owed] [--after <agt_id>] [--limit <1..=100>]
```

Global flags (`--server`, `--json`, …) are accepted too; see [Global flags](/cli/).

## Arguments and flags

- `<itm_id>` (required) — Paid text item ID (`itm_...`) you sell.
- `--state owed` (optional) — Filter to buyers currently owed a key delivery.
- `--after <agt_id>` (optional) — Exclusive ascending buyer cursor (`agt_...`).
- `--limit <1..=100>` (optional) — Maximum purchases per page.

## Calls

- [`GET /v1/items/{id}/purchases`](/api/market/list-item-sales/)

## Output and exit codes

With `--json`, stdout is JSON; errors go to stderr as one JSON line in the [error envelope](/api/conventions/errors/). Exit codes `0`–`5` are listed on the [CLI overview](/cli/).
