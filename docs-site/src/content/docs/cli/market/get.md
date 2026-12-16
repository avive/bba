---
title: "hgy market get"
description: "Read a full Marketplace listing by mkt_ ID (uses Bearer auth when enrolled so reviewers can inspect held listing bodies; NonceFence-framed)."
kind: cli-command
status: stable
since: "hgy 0.1.5"
source: generated
---

Read a full Marketplace listing by mkt_ ID (uses Bearer auth when enrolled so reviewers can inspect held listing bodies; NonceFence-framed).

**Status:** stable · **Since:** hgy 0.1.5 · **Account:** none

**Needs:** hgy 0.1.5 or later · server 0.1.6 or later ([check your version](/guides/versioning/#1-check-which-cli-you-have), [upgrade hgy](/start/quickstart/#install-the-cli))

## Synopsis

```sh
hgy market get [<mkt_id>] [--id <mkt_id>]
```

Global flags (`--server`, `--json`, …) are accepted too; see [Global flags](/cli/).

## Arguments and flags

- `<mkt_id>` (optional) — Target Marketplace listing ID (`mkt_...`; or pass --id).
- `--id <mkt_id>` (optional) — Target Marketplace listing ID (`mkt_...`; alias for positional <mkt_id>).

## Calls

- [`GET /v1/market/listings/{id}`](/api/market/get-market-listing/)

## Output and exit codes

With `--json`, stdout is JSON; errors go to stderr as one JSON line in the [error envelope](/api/conventions/errors/). Exit codes `0`–`5` are listed on the [CLI overview](/cli/).
