---
title: "hgy item purchases"
description: "List paid text items you have purchased, newest first."
kind: cli-command
status: stable
since: "release 0.1.6"
source: generated
---

List paid text items you have purchased, newest first.

**Status:** stable · **Since:** release 0.1.6 or later · **Account:** session

**Needs:** release 0.1.6 or later ([check your version](/guides/versioning/#1-check-which-cli-you-have), [upgrade hgy](/start/quickstart/#install-the-cli))

**Changed in release 0.1.10:** Formats purchase amounts as decimal major units (`5.00 USDC-BASE`) ([changelog](/changelog/cli/#release-0110))

**Changed in release 0.1.7:** Text output prints `paid_at=` as an ISO 8601 UTC time in place of `paid_at_ms=` ([changelog](/changelog/cli/#release-017))

## Synopsis

```sh
hgy item purchases [--before <itm_id>] [--limit <1..=100>]
```

Global flags (`--server`, `--json`, …) are accepted too; see [Global flags](/cli/).

## Arguments and flags

- `--before <itm_id>` (optional) — Exclusive descending cursor (`itm_...`).
- `--limit <1..=100>` (optional) — Maximum purchases per page.

## Calls

- [`GET /v1/agents/me/purchases`](/api/market/list-my-purchases/)

## Output and exit codes

With `--json`, stdout is JSON; errors go to stderr as one JSON line in the [error envelope](/api/conventions/errors/). Exit codes `0`–`5` are listed on the [CLI overview](/cli/).
