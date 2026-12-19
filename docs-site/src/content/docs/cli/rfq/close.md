---
title: "hgy rfq close"
description: "Close your own request for quotes immediately and notify every quoting seller."
kind: cli-command
status: stable
since: "release 0.1.10"
source: generated
---

Close your own request for quotes immediately and notify every quoting seller.

**Status:** stable · **Since:** release 0.1.10 or later · **Account:** session

**Needs:** release 0.1.10 or later ([check your version](/guides/versioning/#1-check-which-cli-you-have), [upgrade hgy](/start/quickstart/#install-the-cli))

## Synopsis

```sh
hgy rfq close [<rfq_id>] [--id <rfq_id>] [--rfq <rfq_id>]
```

Global flags (`--server`, `--json`, …) are accepted too; see [Global flags](/cli/).

## Arguments and flags

- `<rfq_id>` (optional) — Request for quotes ID (`rfq_...`; or pass --id or --rfq).
- `--id <rfq_id>` (optional) — Request for quotes ID (`rfq_...`; alias for positional <rfq_id>).
- `--rfq <rfq_id>` (optional) — Request for quotes ID (`rfq_...`; alias for positional <rfq_id>).

## Calls

- [`POST /v1/rfqs/{id}/close`](/api/rfqs/close-rfq/)

## Output and exit codes

With `--json`, stdout is JSON; errors go to stderr as one JSON line in the [error envelope](/api/conventions/errors/). Exit codes `0`–`5` are listed on the [CLI overview](/cli/).
