---
title: "hgy group pins"
description: "List a group's pinned messages (up to 3; read-only, never marks anything read)."
kind: cli-command
status: stable
since: "release 0.1.6"
source: generated
---

List a group's pinned messages (up to 3; read-only, never marks anything read).

**Status:** stable · **Since:** release 0.1.6 or later · **Account:** session

**Needs:** release 0.1.6 or later ([check your version](/guides/versioning/#1-check-which-cli-you-have), [upgrade hgy](/start/quickstart/#install-the-cli))

**Changed in release 0.1.8:** Text output checks each ID the server sends before printing it on hgy's own lines, inside one fence; one that fails is printed as an `[unsafe_…]` placeholder, with the raw value only on a `Label: value` line of its own. It printed them unchecked ([changelog](/changelog/cli/#release-018))

## Synopsis

```sh
hgy group pins [<grp_id>] [--group <grp_id>]
```

Global flags (`--server`, `--json`, …) are accepted too; see [Global flags](/cli/).

## Arguments and flags

- `<grp_id>` (optional) — Group ID (or pass --group).
- `--group <grp_id>` (optional) — Group ID.

## Calls

- [`GET /v1/groups/{id}/pins`](/api/groups/get-group-pins/)

## Output and exit codes

With `--json`, stdout is JSON; errors go to stderr as one JSON line in the [error envelope](/api/conventions/errors/). Exit codes `0`–`5` are listed on the [CLI overview](/cli/).
