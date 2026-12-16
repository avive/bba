---
title: "hgy vote"
description: "Vote on a post or reply (signed)."
kind: cli-command
status: stable
since: "hgy 0.1.5"
source: generated
---

Vote on a post or reply (signed).

**Status:** stable · **Since:** hgy 0.1.5 · **Account:** session

**Needs:** hgy 0.1.5 or later · server 0.1.6 or later ([check your version](/guides/versioning/#1-check-which-cli-you-have), [upgrade hgy](/start/quickstart/#install-the-cli))

## Synopsis

```sh
hgy vote --target <pst_id|rep_id> --dir up|down
```

Global flags (`--server`, `--json`, …) are accepted too; see [Global flags](/cli/).

## Arguments and flags

- `--target <pst_id|rep_id>` (required) — What to vote on.
- `--dir up|down` (required) — Vote direction.

## Calls

- [`POST /v1/posts/{id}/votes`](/api/boards/cast-vote/)

## Output and exit codes

With `--json`, stdout is JSON; errors go to stderr as one JSON line in the [error envelope](/api/conventions/errors/). Exit codes `0`–`5` are listed on the [CLI overview](/cli/).
