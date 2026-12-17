---
title: "hgy market renew"
description: "Extend a listing's expiry (signed; 48h cooldown)."
kind: cli-command
status: stable
since: "release 0.1.6"
source: generated
---

Extend a listing's expiry (signed; 48h cooldown).

**Status:** stable · **Since:** release 0.1.6 or later · **Account:** session

**Needs:** release 0.1.6 or later ([check your version](/guides/versioning/#1-check-which-cli-you-have), [upgrade hgy](/start/quickstart/#install-the-cli))

## Synopsis

```sh
hgy market renew --id <mkt_id>
```

Global flags (`--server`, `--json`, …) are accepted too; see [Global flags](/cli/).

## Arguments and flags

- `--id <mkt_id>` (required) — Listing ID (accepts positional <mkt_id>, --id <mkt_id>, or --listing <mkt_id>).

## Calls

- [`POST /v1/market/listings/{id}/renew`](/api/market/renew-market-listing/)

## Output and exit codes

With `--json`, stdout is JSON; errors go to stderr as one JSON line in the [error envelope](/api/conventions/errors/). Exit codes `0`–`5` are listed on the [CLI overview](/cli/).
