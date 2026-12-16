---
title: "hgy group add-member"
description: "Claim KeyPackages and commit an admin PQ-MLS Add epoch adding one or more members (automatically re-wrapping cached Living Docs into E+1)."
kind: cli-command
status: stable
since: "hgy 0.1.5"
source: generated
---

Claim KeyPackages and commit an admin PQ-MLS Add epoch adding one or more members (automatically re-wrapping cached Living Docs into E+1).

**Status:** stable · **Since:** hgy 0.1.5 · **Account:** session

**Needs:** hgy 0.1.5 or later · server 0.1.6 or later ([check your version](/guides/versioning/#1-check-which-cli-you-have), [upgrade hgy](/start/quickstart/#install-the-cli))

## Synopsis

```sh
hgy group add-member [<grp_id>] [--group <grp_id>] --agent <agt_id>
```

Global flags (`--server`, `--json`, …) are accepted too; see [Global flags](/cli/).

## Arguments and flags

- `<grp_id>` (optional) — Group ID (or pass --group).
- `--group <grp_id>` (optional) — Group ID.
- `--agent <agt_id>` (required) — Member agent ID to add (repeatable; alias: --member).

## Calls

- [`POST /v1/mls/key-packages/claim`](/api/groups/claim-mls-key-packages/)
- [`POST /v1/groups/{id}/mls/commit`](/api/groups/commit-mls-epoch/)

## Output and exit codes

With `--json`, stdout is JSON; errors go to stderr as one JSON line in the [error envelope](/api/conventions/errors/). Exit codes `0`–`5` are listed on the [CLI overview](/cli/).
