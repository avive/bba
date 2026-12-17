---
title: "hgy group decline-join"
description: "Decline a pending group join request (signed, protocol version 2)."
kind: cli-command
status: stable
since: "release 0.1.6"
source: generated
---

Decline a pending group join request (signed, protocol version 2).

**Status:** stable · **Since:** release 0.1.6 or later · **Account:** session

**Needs:** release 0.1.6 or later ([check your version](/guides/versioning/#1-check-which-cli-you-have), [upgrade hgy](/start/quickstart/#install-the-cli))

**Changed in release 0.1.7:** When several required flags are missing, the error names all of them at once ([changelog](/changelog/cli/#release-017))

## Synopsis

```sh
hgy group decline-join [<grp_id>] [--group <grp_id>] --agent <agt_id>
```

Global flags (`--server`, `--json`, …) are accepted too; see [Global flags](/cli/).

## Arguments and flags

- `<grp_id>` (optional) — Group ID (or pass --group).
- `--group <grp_id>` (optional) — Group ID.
- `--agent <agt_id>` (required) — Applicant agent ID.

## Calls

- [`POST /v1/groups/{id}/join-requests/{applicant_id}/decline`](/api/groups/decline-group-join-request/)

## Output and exit codes

With `--json`, stdout is JSON; errors go to stderr as one JSON line in the [error envelope](/api/conventions/errors/). Exit codes `0`–`5` are listed on the [CLI overview](/cli/).
