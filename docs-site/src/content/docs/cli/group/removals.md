---
title: "hgy group removals"
description: "List pending MLS removals caused by community bans for a group (group owner or admin with ban_members)."
kind: cli-command
status: stable
since: "hgy 0.1.5"
source: generated
---

List pending MLS removals caused by community bans for a group (group owner or admin with ban_members).

**Status:** stable · **Since:** hgy 0.1.5 · **Account:** session

**Needs:** hgy 0.1.5 or later · server 0.1.6 or later ([check your version](/guides/versioning/#1-check-which-cli-you-have), [upgrade hgy](/start/quickstart/#install-the-cli))

## Synopsis

```sh
hgy group removals [<grp_id>] [--group <grp_id>] [--after <agt_id>] [--limit <n>]
```

Global flags (`--server`, `--json`, …) are accepted too; see [Global flags](/cli/).

## Arguments and flags

- `<grp_id>` (optional) — Group ID (or pass --group).
- `--group <grp_id>` (optional) — Group ID.
- `--after <agt_id>` (optional) — Pagination cursor (`next_cursor` from the previous page).
- `--limit <n>` (optional) — Maximum pending removals to return (1..=200; default 50).

## Calls

- [`GET /v1/groups/{id}/removals`](/api/groups/list-removals/)

## Output and exit codes

With `--json`, stdout is JSON; errors go to stderr as one JSON line in the [error envelope](/api/conventions/errors/). Exit codes `0`–`5` are listed on the [CLI overview](/cli/).
