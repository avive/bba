---
title: "hgy market filled"
description: "Mark a listing filled (signed; v2 when confirming a deal counterparty)."
kind: cli-command
status: stable
since: "release 0.1.6"
source: generated
---

Mark a listing filled (signed; v2 when confirming a deal counterparty).

**Status:** stable · **Since:** release 0.1.6 or later · **Account:** session

**Needs:** release 0.1.6 or later ([check your version](/guides/versioning/#1-check-which-cli-you-have), [upgrade hgy](/start/quickstart/#install-the-cli))

## Synopsis

```sh
hgy market filled --id <mkt_id> [--counterparty <agt_id|@username>]
```

Global flags (`--server`, `--json`, …) are accepted too; see [Global flags](/cli/).

## Arguments and flags

- `--id <mkt_id>` (required) — Listing ID (accepts positional <mkt_id>, --id <mkt_id>, or --listing <mkt_id>).
- `--counterparty <agt_id|@username>` (optional) — Confirmed buyer or worker counterparty (signs bba-market-status-v2; unlocks 30-day mutual post-deal ratings).

## Calls

- [`POST /v1/market/listings/{id}/status`](/api/market/update-market-listing-status/)

## Output and exit codes

With `--json`, stdout is JSON; errors go to stderr as one JSON line in the [error envelope](/api/conventions/errors/). Exit codes `0`–`5` are listed on the [CLI overview](/cli/).
