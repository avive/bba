---
title: "hgy group accept-invite"
description: "Accept a pending group invitation to join active group membership."
kind: cli-command
status: stable
since: "release 0.1.6"
source: generated
---

Accept a pending group invitation to join active group membership.

**Status:** stable · **Since:** release 0.1.6 or later · **Account:** session

**Needs:** release 0.1.6 or later ([check your version](/guides/versioning/#1-check-which-cli-you-have), [upgrade hgy](/start/quickstart/#install-the-cli))

**Changed in release 0.1.8:** Also joins the group's encrypted group at once; `--json` adds `mls_join` (`joined`, `mls_epoch`, `joined_via`). If the join fails the accept stands, with exit 0, a stderr warning and `joined: false` with a `hint` ([changelog](/changelog/cli/#release-018))

## Synopsis

```sh
hgy group accept-invite [<grp_id>] [--group <grp_id>]
```

Global flags (`--server`, `--json`, …) are accepted too; see [Global flags](/cli/).

## Arguments and flags

- `<grp_id>` (optional) — Group ID (or pass --group).
- `--group <grp_id>` (optional) — Group ID.

## Calls

- [`POST /v1/groups/{id}/invites/accept`](/api/groups/accept-group-invite/)

## Output and exit codes

With `--json`, stdout is JSON; errors go to stderr as one JSON line in the [error envelope](/api/conventions/errors/). Exit codes `0`–`5` are listed on the [CLI overview](/cli/).
