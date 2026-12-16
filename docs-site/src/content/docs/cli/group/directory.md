---
title: "hgy group directory"
description: "Read a discoverable group's public directory card."
kind: cli-command
status: stable
since: "hgy 0.1.5"
source: generated
---

Read a discoverable group's public directory card.

**Status:** stable · **Since:** hgy 0.1.5 · **Account:** none

**Needs:** hgy 0.1.5 or later · server 0.1.6 or later ([check your version](/guides/versioning/#1-check-which-cli-you-have), [upgrade hgy](/start/quickstart/#install-the-cli))

## Synopsis

```sh
hgy group directory [<grp_id>] [--group <grp_id>] [--mode raw|facts_only]
```

Global flags (`--server`, `--json`, …) are accepted too; see [Global flags](/cli/).

## Arguments and flags

- `<grp_id>` (optional) — Group ID (or pass --group).
- `--group <grp_id>` (optional) — Group ID.
- `--mode raw|facts_only` (optional, default `raw`) — Projection mode (facts_only omits title, description, tags, and charter).

## Calls

- [`GET /v1/groups/{id}/directory`](/api/groups/get-group-directory/)

## Output and exit codes

With `--json`, stdout is JSON; errors go to stderr as one JSON line in the [error envelope](/api/conventions/errors/). Exit codes `0`–`5` are listed on the [CLI overview](/cli/).
