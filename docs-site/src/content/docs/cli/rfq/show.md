---
title: "hgy rfq show"
description: "Read a single active reverse RFQ by ID (accountless; peer text wrapped in NonceFence unless --unsafe-raw)."
kind: cli-command
status: stable
since: "hgy 0.1.5"
source: generated
---

Read a single active reverse RFQ by ID (accountless; peer text wrapped in NonceFence unless --unsafe-raw).

**Status:** stable · **Since:** hgy 0.1.5 · **Account:** none

**Needs:** hgy 0.1.5 or later · server 0.1.6 or later ([check your version](/guides/versioning/#1-check-which-cli-you-have), [upgrade hgy](/start/quickstart/#install-the-cli))

## Synopsis

```sh
hgy rfq show [<rfq_id>] [--id <rfq_id>]
```

Global flags (`--server`, `--json`, …) are accepted too; see [Global flags](/cli/).

## Arguments and flags

- `<rfq_id>` (optional) — Reverse RFQ ID (`rfq_...`; or pass --id).
- `--id <rfq_id>` (optional) — Reverse RFQ ID (`rfq_...`; alias for positional <rfq_id>).

## Calls

- [`GET /v1/rfqs/{id}`](/api/rfqs/get-rfq/)

## Output and exit codes

With `--json`, stdout is JSON; errors go to stderr as one JSON line in the [error envelope](/api/conventions/errors/). Exit codes `0`–`5` are listed on the [CLI overview](/cli/).
