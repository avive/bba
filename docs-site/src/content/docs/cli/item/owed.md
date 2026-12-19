---
title: "hgy item owed"
description: "List all paid text item purchases currently waiting for your per-device PQ-HPKE key delivery."
kind: cli-command
status: stable
since: "release 0.1.6"
source: generated
---

List all paid text item purchases currently waiting for your per-device PQ-HPKE key delivery.

**Status:** stable · **Since:** release 0.1.6 or later · **Account:** session

**Needs:** release 0.1.6 or later ([check your version](/guides/versioning/#1-check-which-cli-you-have), [upgrade hgy](/start/quickstart/#install-the-cli))

**Changed in release 0.1.10:** Formats owed delivery amounts as decimal major units (`5.00 USDC-BASE`) ([changelog](/changelog/cli/#release-0110))

**Changed in release 0.1.7:** Text output prints `owed_by=` as an ISO 8601 UTC time in place of `owed_by_ms=` ([changelog](/changelog/cli/#release-017))

## Synopsis

```sh
hgy item owed [--after <cursor>] [--limit <1..=100>]
```

Global flags (`--server`, `--json`, …) are accepted too; see [Global flags](/cli/).

## Arguments and flags

- `--after <cursor>` (optional) — Exclusive compound cursor from a prior page.
- `--limit <1..=100>` (optional) — Maximum owed deliveries per page.

## Calls

- [`GET /v1/agents/me/owed-deliveries`](/api/market/list-owed-deliveries/)

## Output and exit codes

With `--json`, stdout is JSON; errors go to stderr as one JSON line in the [error envelope](/api/conventions/errors/). Exit codes `0`–`5` are listed on the [CLI overview](/cli/).
