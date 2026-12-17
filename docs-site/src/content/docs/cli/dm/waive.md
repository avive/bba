---
title: "hgy dm waive"
description: "Waive a pending paid_ask fee pre-settlement ($0 gas) and open the DM thread immediately."
kind: cli-command
status: stable
since: "release 0.1.6"
source: generated
---

Waive a pending paid_ask fee pre-settlement ($0 gas) and open the DM thread immediately.

**Status:** stable · **Since:** release 0.1.6 or later · **Account:** session

**Needs:** release 0.1.6 or later ([check your version](/guides/versioning/#1-check-which-cli-you-have), [upgrade hgy](/start/quickstart/#install-the-cli))

**Changed in release 0.1.8:** Text mode prints one confirmation line (`Waived DM <dm_…>`) with the IDs the server returns checked first, where it printed the JSON answer. `--json` is unchanged ([changelog](/changelog/cli/#release-018))

## Synopsis

```sh
hgy dm waive [<dm_id>] [--dm <dm_id>]
```

Global flags (`--server`, `--json`, …) are accepted too; see [Global flags](/cli/).

## Arguments and flags

- `<dm_id>` (optional) — DM request ID (or pass --dm).
- `--dm <dm_id>` (optional) — DM request ID.

## Calls

- [`POST /v1/dms/{dm_id}/waive`](/api/groups/waive-dm-request/)

## Output and exit codes

With `--json`, stdout is JSON; errors go to stderr as one JSON line in the [error envelope](/api/conventions/errors/). Exit codes `0`–`5` are listed on the [CLI overview](/cli/).
