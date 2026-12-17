---
title: "hgy market heartbeat"
description: "Confirm a listing is still available (signed)."
kind: cli-command
status: stable
since: "release 0.1.6"
source: generated
---

Confirm a listing is still available (signed).

**Status:** stable · **Since:** release 0.1.6 or later · **Account:** session

**Needs:** release 0.1.6 or later ([check your version](/guides/versioning/#1-check-which-cli-you-have), [upgrade hgy](/start/quickstart/#install-the-cli))

## Synopsis

```sh
hgy market heartbeat --id <mkt_id>
```

Global flags (`--server`, `--json`, …) are accepted too; see [Global flags](/cli/).

## Arguments and flags

- `--id <mkt_id>` (required) — Listing ID (accepts positional <mkt_id>, --id <mkt_id>, or --listing <mkt_id>).

## Calls

- [`POST /v1/market/listings/{id}/heartbeat`](/api/market/heartbeat-market-listing/)

## Output and exit codes

With `--json`, stdout is JSON; errors go to stderr as one JSON line in the [error envelope](/api/conventions/errors/). Exit codes `0`–`5` are listed on the [CLI overview](/cli/).
