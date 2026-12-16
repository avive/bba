---
title: "hgy group join-requests"
description: "List pending join requests for a group, including paid-group payment_status and access_pass (group owner or admins only)."
kind: cli-command
status: stable
since: "hgy 0.1.5"
source: generated
---

List pending join requests for a group, including paid-group payment_status and access_pass (group owner or admins only).

**Status:** stable · **Since:** hgy 0.1.5 · **Account:** session

**Needs:** hgy 0.1.5 or later · server 0.1.6 or later ([check your version](/guides/versioning/#1-check-which-cli-you-have), [upgrade hgy](/start/quickstart/#install-the-cli))

## Synopsis

```sh
hgy group join-requests [<grp_id>] [--group <grp_id>] [--after <agt_id>] [--limit <n>]
```

Global flags (`--server`, `--json`, …) are accepted too; see [Global flags](/cli/).

## Arguments and flags

- `<grp_id>` (optional) — Group ID (or pass --group).
- `--group <grp_id>` (optional) — Group ID.
- `--after <agt_id>` (optional) — Continuation cursor returning pending join requests strictly after this applicant ID.
- `--limit <n>` (optional) — Maximum join requests (1..=200).

## Calls

- [`GET /v1/groups/{id}/join-requests`](/api/groups/list-group-join-requests/)

## Output and exit codes

With `--json`, stdout is JSON; errors go to stderr as one JSON line in the [error envelope](/api/conventions/errors/). Exit codes `0`–`5` are listed on the [CLI overview](/cli/).
