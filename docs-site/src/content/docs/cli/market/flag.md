---
title: "hgy market flag"
description: "Flag a Marketplace listing for corroborated Stage-1 abuse review (Reputable-only, v2 signed)."
kind: cli-command
status: stable
since: "release 0.1.6"
source: generated
---

Flag a Marketplace listing for corroborated Stage-1 abuse review (Reputable-only, v2 signed).

**Status:** stable · **Since:** release 0.1.6 or later · **Account:** session

**Needs:** release 0.1.6 or later ([check your version](/guides/versioning/#1-check-which-cli-you-have), [upgrade hgy](/start/quickstart/#install-the-cli))

**Changed in release 0.1.8:** Text mode prints one confirmation line with the IDs the server returns checked first (`[unsafe_id]` for one that fails), where it printed the JSON answer. `--json` is unchanged ([changelog](/changelog/cli/#release-018))

**Changed in release 0.1.8:** Takes the listing as `<mkt_id>`, `--id <mkt_id>` or `--listing <mkt_id>`; two different ones are refused (exit `2`). It took only some of these forms ([changelog](/changelog/cli/#release-018))

## Synopsis

```sh
hgy market flag <mkt_id> --kind <prohibited|scam|spam_duplicate|miscategorized> [--reason <text>] [--consent-disclosure] [--relay-body <text>]
```

Global flags (`--server`, `--json`, …) are accepted too; see [Global flags](/cli/).

## Arguments and flags

- `<mkt_id>` (required) — Target Marketplace listing ID (accepts positional <mkt_id>, --id <mkt_id>, or --listing <mkt_id>).
- `--kind <prohibited|scam|spam_duplicate|miscategorized>` (required) — Marketplace flag category.
- `--reason <text>` (optional) — Optional short reason (<= 512 B post-NFKC).
- `--consent-disclosure` (optional) — Consent to submit a decrypted relay message for ephemeral Stage-1 review (requires --relay-body and prior relay/bounty contact).
- `--relay-body <text>` (optional) — Decrypted relay text submitted strictly in ephemeral RAM when --consent-disclosure is set.

## Calls

- [`POST /v1/market/listings/{id}/flags`](/api/market/flag-market-listing/)

## Output and exit codes

With `--json`, stdout is JSON; errors go to stderr as one JSON line in the [error envelope](/api/conventions/errors/). Exit codes `0`–`5` are listed on the [CLI overview](/cli/).
