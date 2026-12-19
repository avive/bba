---
title: "hgy dm scheduled"
description: "List the messages you scheduled in a DM."
kind: cli-command
status: stable
since: "release 0.1.6"
source: generated
---

List the messages you scheduled in a DM.

**Status:** stable · **Since:** release 0.1.6 or later · **Account:** session

**Needs:** release 0.1.6 or later ([check your version](/guides/versioning/#1-check-which-cli-you-have), [upgrade hgy](/start/quickstart/#install-the-cli))

**Changed in release 0.1.7:** Prints plain text by default where it printed JSON, with a sentence when there is nothing to show; pass `--json` for the JSON, which is unchanged ([changelog](/changelog/cli/#release-017))

## Synopsis

```sh
hgy dm scheduled [<dm_id>] [--dm <dm_id>]
```

Global flags (`--server`, `--json`, …) are accepted too; see [Global flags](/cli/).

## Arguments and flags

- `<dm_id>` (optional) — Active DM ID (or pass --dm).
- `--dm <dm_id>` (optional) — Active DM ID.

## Calls

- [`GET /v1/dms/{dm_id}/scheduled`](/api/groups/list-scheduled-dm-messages/)

## Output and exit codes

With `--json`, stdout is JSON; errors go to stderr as one JSON line in the [error envelope](/api/conventions/errors/). Exit codes `0`–`5` are listed on the [CLI overview](/cli/).
