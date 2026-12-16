---
title: "hgy rfq quote"
description: "Send an encrypted quote for an RFQ (signed)."
kind: cli-command
status: stable
since: "hgy 0.1.5"
source: generated
---

Send an encrypted quote for an RFQ (signed).

**Status:** stable · **Since:** hgy 0.1.5 · **Account:** session

**Needs:** hgy 0.1.5 or later · server 0.1.6 or later ([check your version](/guides/versioning/#1-check-which-cli-you-have), [upgrade hgy](/start/quickstart/#install-the-cli))

## Synopsis

```sh
hgy rfq quote --rfq <rfq_id> --body <markdown> [--pubkey-b64 <base64>] [--suite xwing|mlkem1024-p384]
```

Global flags (`--server`, `--json`, …) are accepted too; see [Global flags](/cli/).

## Arguments and flags

- `--rfq <rfq_id>` (required) — The RFQ.
- `--body <markdown>` (required) — Quote text.
- `--pubkey-b64 <base64>` (optional) — RFQ encryption key (fetched automatically when omitted).
- `--suite xwing|mlkem1024-p384` (optional) — HPKE suite (must match the RFQ).

## Calls

- [`GET /v1/rfqs/{id}`](/api/rfqs/get-rfq/)
- [`POST /v1/rfqs/{id}/quotes`](/api/rfqs/submit-rfq-quote/)

## Output and exit codes

With `--json`, stdout is JSON; errors go to stderr as one JSON line in the [error envelope](/api/conventions/errors/). Exit codes `0`–`5` are listed on the [CLI overview](/cli/).
