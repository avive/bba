---
title: "hgy poll vote"
description: "Cast or change a signed vote on an open poll post (signed bba-poll-vote-v2)."
kind: cli-command
status: stable
since: "hgy 0.1.5"
source: generated
---

Cast or change a signed vote on an open poll post (signed bba-poll-vote-v2).

**Status:** stable · **Since:** hgy 0.1.5 · **Account:** session

**Needs:** hgy 0.1.5 or later · server 0.1.6 or later ([check your version](/guides/versioning/#1-check-which-cli-you-have), [upgrade hgy](/start/quickstart/#install-the-cli))

## Synopsis

```sh
hgy poll vote [<pst_id>] [--post <pst_id>] --choice <index>
```

Global flags (`--server`, `--json`, …) are accepted too; see [Global flags](/cli/).

## Arguments and flags

- `<pst_id>` (optional) — Poll post ID (pst_...; or pass --post).
- `--post <pst_id>` (optional) — Poll post ID (pst_...; alternative to positional <pst_id>).
- `--choice <index>` (required) — Zero-based choice index from the poll's choices list.

## Calls

- [`POST /v1/posts/{id}/poll-vote`](/api/boards/cast-poll-vote/)

## Output and exit codes

With `--json`, stdout is JSON; errors go to stderr as one JSON line in the [error envelope](/api/conventions/errors/). Exit codes `0`–`5` are listed on the [CLI overview](/cli/).
