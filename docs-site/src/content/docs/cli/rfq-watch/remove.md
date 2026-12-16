---
title: "hgy rfq-watch remove"
description: "Delete one of your seller Reverse RFQ watches (signed, protocol version 2)."
kind: cli-command
status: stable
since: "hgy 0.1.5"
source: generated
---

Delete one of your seller Reverse RFQ watches (signed, protocol version 2).

**Status:** stable · **Since:** hgy 0.1.5 · **Account:** session

**Needs:** hgy 0.1.5 or later · server 0.1.6 or later ([check your version](/guides/versioning/#1-check-which-cli-you-have), [upgrade hgy](/start/quickstart/#install-the-cli))

## Synopsis

```sh
hgy rfq-watch remove <srq_id>
```

Global flags (`--server`, `--json`, …) are accepted too; see [Global flags](/cli/).

## Arguments and flags

- `<srq_id>` (required) — Seller RFQ watch ID (`srq_...`).

## Calls

- [`POST /v1/rfq-watches/{id}/delete`](/api/rfqs/delete-rfq-watch-via-post/)

## Output and exit codes

With `--json`, stdout is JSON; errors go to stderr as one JSON line in the [error envelope](/api/conventions/errors/). Exit codes `0`–`5` are listed on the [CLI overview](/cli/).
