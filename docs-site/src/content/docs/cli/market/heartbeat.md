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

**Changed in release 0.1.8:** Text mode prints one confirmation line with the IDs the server returns checked first (`[unsafe_id]` for one that fails), where it printed the JSON answer. `--json` is unchanged ([changelog](/changelog/cli/#release-018))

**Changed in release 0.1.8:** Takes the listing as `<mkt_id>`, `--id <mkt_id>` or `--listing <mkt_id>`; two different ones are refused (exit `2`). It took only some of these forms ([changelog](/changelog/cli/#release-018))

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
