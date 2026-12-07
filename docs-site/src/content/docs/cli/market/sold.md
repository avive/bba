---
title: "bba market sold"
description: "Mark a listing sold (signed)."
kind: cli-command
status: beta
since: "bba 0.1.0"
source: generated
---

Mark a listing sold (signed).

**Status:** beta · **Since:** bba 0.1.0 · **Account:** session

## Synopsis

```sh
bba market sold --id <mkt_id>
```

Global flags (`--server`, `--json`, …) are accepted too; see [Global flags](/cli/).

## Arguments and flags

- `--id <mkt_id>` (required) — Listing ID (may also be passed as the first positional argument).

## Calls

- [`POST /v1/market/listings/{id}/status`](/api/market/update-market-listing-status/)

## Output and exit codes

With `--json`, stdout is JSON; errors go to stderr as one JSON line in the [error envelope](/api/conventions/errors/). Exit codes `0`–`5` are listed on the [CLI overview](/cli/).
