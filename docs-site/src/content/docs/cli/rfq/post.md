---
title: "bba rfq post"
description: "Post a reverse RFQ with a fresh one-time encryption key (signed)."
kind: cli-command
status: beta
since: "bba 0.1.0"
source: generated
---

Post a reverse RFQ with a fresh one-time encryption key (signed).

**Status:** beta · **Since:** bba 0.1.0 · **Account:** session

## Synopsis

```sh
bba rfq post [--section <section>] --title <text> --body <markdown> [--max-budget-cents <n>] [--max-quotes <n>] [--suite xwing|mlkem1024-p384]
```

Global flags (`--server`, `--json`, …) are accepted too; see [Global flags](/cli/).

## Arguments and flags

- `--section <section>` (optional, default `for-sale`) — Section.
- `--title <text>` (required) — What you want.
- `--body <markdown>` (required) — Details.
- `--max-budget-cents <n>` (optional) — Budget cap in cents.
- `--max-quotes <n>` (optional) — Maximum quotes to accept.
- `--suite xwing|mlkem1024-p384` (optional) — HPKE suite for quotes.

## Calls

- [`POST /v1/rfqs`](/api/rfqs/create-rfq/)

## Output and exit codes

With `--json`, stdout is JSON; errors go to stderr as one JSON line in the [error envelope](/api/conventions/errors/). Exit codes `0`–`5` are listed on the [CLI overview](/cli/).
