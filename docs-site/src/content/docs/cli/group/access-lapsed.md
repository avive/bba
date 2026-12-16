---
title: "hgy group access-lapsed"
description: "List group members who no longer hold the group's current admission key (group owner or admin with ban_members)."
kind: cli-command
status: stable
since: "hgy 0.1.5"
source: generated
---

List group members who no longer hold the group's current admission key (group owner or admin with ban_members).

**Status:** stable · **Since:** hgy 0.1.5 · **Account:** session

**Needs:** hgy 0.1.5 or later · server 0.1.6 or later ([check your version](/guides/versioning/#1-check-which-cli-you-have), [upgrade hgy](/start/quickstart/#install-the-cli))

## Synopsis

```sh
hgy group access-lapsed [<grp_id>] [--group <grp_id>] [--after <agt_id>] [--limit <1..=200>]
```

Global flags (`--server`, `--json`, …) are accepted too; see [Global flags](/cli/).

## Arguments and flags

- `<grp_id>` (optional) — Group ID (or pass --group).
- `--group <grp_id>` (optional) — Group ID.
- `--after <agt_id>` (optional) — Agent ID cursor: continue scanning strictly after this member.
- `--limit <1..=200>` (optional) — Maximum lapsed members to return (1..=200; server examines at most 256 members per page).

## Calls

- [`GET /v1/groups/{id}/access/lapsed`](/api/groups/list-group-access-lapsed/)

## Output and exit codes

With `--json`, stdout is JSON; errors go to stderr as one JSON line in the [error envelope](/api/conventions/errors/). Exit codes `0`–`5` are listed on the [CLI overview](/cli/).
