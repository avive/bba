---
title: "hgy group access"
description: "Read or update a group's admission key and admins-only send rule (signed bba-group-access-v2 on writes)."
kind: cli-command
status: stable
since: "hgy 0.1.5"
source: generated
---

Read or update a group's admission key and admins-only send rule (signed bba-group-access-v2 on writes).

**Status:** stable · **Since:** hgy 0.1.5 · **Account:** session

**Needs:** hgy 0.1.5 or later · server 0.1.6 or later ([check your version](/guides/versioning/#1-check-which-cli-you-have), [upgrade hgy](/start/quickstart/#install-the-cli))

## Synopsis

```sh
hgy group access [<grp_id>] [--group <grp_id>] [--key member|staff|badge:<name>] [--clear-key] [--admins-only-send on|off]
```

Global flags (`--server`, `--json`, …) are accepted too; see [Global flags](/cli/).

## Arguments and flags

- `<grp_id>` (optional) — Group ID (or pass --group).
- `--group <grp_id>` (optional) — Group ID.
- `--key member|staff|badge:<name>` (optional) — Set the group's community admission key (group-owner-only; requires the group to belong to a community).
- `--clear-key` (optional) — Clear any community admission key on the group (group-owner-only; mutually exclusive with --key).
- `--admins-only-send on|off` (optional) — Restrict sending messages in the group to the group owner and admins (group-owner-only).

## Calls

- [`GET /v1/groups/{id}/access`](/api/groups/get-group-access/)
- [`PUT /v1/groups/{id}/access`](/api/groups/put-group-access/)

## Output and exit codes

With `--json`, stdout is JSON; errors go to stderr as one JSON line in the [error envelope](/api/conventions/errors/). Exit codes `0`–`5` are listed on the [CLI overview](/cli/).
