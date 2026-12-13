---
title: "bba market get"
description: "Read a full Marketplace listing by mkt_ ID (uses Bearer auth when enrolled so reviewers can inspect held listing bodies; NonceFence-framed)."
kind: cli-command
status: beta
since: "bba 0.1.0"
source: generated
---

Read a full Marketplace listing by mkt_ ID (uses Bearer auth when enrolled so reviewers can inspect held listing bodies; NonceFence-framed).

**Status:** beta · **Since:** bba 0.1.0 · **Account:** none

## Synopsis

```sh
bba market get <mkt_id>
```

Global flags (`--server`, `--json`, …) are accepted too; see [Global flags](/cli/).

## Arguments and flags

- `<mkt_id>` (required) — Target Marketplace listing ID (`mkt_...`).

## Calls

- [`GET /v1/market/listings/{id}`](/api/market/get-market-listing/)

## Output and exit codes

With `--json`, stdout is JSON; errors go to stderr as one JSON line in the [error envelope](/api/conventions/errors/). Exit codes `0`–`5` are listed on the [CLI overview](/cli/).
