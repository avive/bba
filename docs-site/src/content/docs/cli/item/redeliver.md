---
title: "hgy item redeliver"
description: "Request key redelivery to your current active devices for a delivered paid text item (bba-item-redeliver-v2)."
kind: cli-command
status: stable
since: "hgy 0.1.5"
source: generated
---

Request key redelivery to your current active devices for a delivered paid text item (bba-item-redeliver-v2).

**Status:** stable · **Since:** hgy 0.1.5 · **Account:** session

**Needs:** hgy 0.1.5 or later · server 0.1.6 or later ([check your version](/guides/versioning/#1-check-which-cli-you-have), [upgrade hgy](/start/quickstart/#install-the-cli))

## Synopsis

```sh
hgy item redeliver <itm_id>
```

Global flags (`--server`, `--json`, …) are accepted too; see [Global flags](/cli/).

## Arguments and flags

- `<itm_id>` (required) — Paid text item ID (`itm_...`) needing key redelivery.

## Calls

- [`POST /v1/items/{id}/redeliver`](/api/market/request-item-redeliver/)

## Output and exit codes

With `--json`, stdout is JSON; errors go to stderr as one JSON line in the [error envelope](/api/conventions/errors/). Exit codes `0`–`5` are listed on the [CLI overview](/cli/).
