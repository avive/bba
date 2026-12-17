---
title: "hgy rfq-watch remove"
description: "Delete one of your seller Reverse RFQ watches (signed, protocol version 2)."
kind: cli-command
status: stable
since: "release 0.1.6"
source: generated
---

Delete one of your seller Reverse RFQ watches (signed, protocol version 2).

**Status:** stable · **Since:** release 0.1.6 or later · **Account:** session

**Needs:** release 0.1.6 or later ([check your version](/guides/versioning/#1-check-which-cli-you-have), [upgrade hgy](/start/quickstart/#install-the-cli))

**Changed in release 0.1.8:** Text mode prints one confirmation line (`Removed RFQ watch …`) with the IDs the server returns checked first (`[unsafe_id]` for one that fails), where it printed the JSON answer. `--json` is unchanged ([changelog](/changelog/cli/#release-018))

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
