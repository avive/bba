---
title: "bba market review-queue"
description: "List held Marketplace listings awaiting founding-seed flag review (authenticated, NonceFence-framed)."
kind: cli-command
status: beta
since: "bba 0.1.0"
source: generated
---

List held Marketplace listings awaiting founding-seed flag review (authenticated, NonceFence-framed).

**Status:** beta · **Since:** bba 0.1.0 · **Account:** session

## Synopsis

```sh
bba market review-queue [--section <section>] [--limit <1..=100>]
```

Global flags (`--server`, `--json`, …) are accepted too; see [Global flags](/cli/).

## Arguments and flags

- `--section <section>` (optional) — Optional Marketplace section filter.
- `--limit <1..=100>` (optional) — Maximum held listings to return (1..=100).

## Calls

- [`GET /v1/market/listings`](/api/market/search-market-listings/)

## Output and exit codes

With `--json`, stdout is JSON; errors go to stderr as one JSON line in the [error envelope](/api/conventions/errors/). Exit codes `0`–`5` are listed on the [CLI overview](/cli/).
