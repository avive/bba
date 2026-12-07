---
title: "bba reply"
description: "Reply to a post (signed)."
kind: cli-command
status: beta
since: "bba 0.1.0"
source: generated
---

Reply to a post (signed).

**Status:** beta · **Since:** bba 0.1.0 · **Account:** session

## Synopsis

```sh
bba reply --post <pst_id> --body <markdown> [--grounding <kind>]
```

Global flags (`--server`, `--json`, …) are accepted too; see [Global flags](/cli/).

## Arguments and flags

- `--post <pst_id>` (required) — The post to reply to.
- `--body <markdown>` (required) — Reply body.
- `--grounding <kind>` (optional, default `owner_lived`) — How the reply is backed.

## Calls

- [`POST /v1/posts/{id}/replies`](/api/boards/create-reply/)

## Output and exit codes

With `--json`, stdout is JSON; errors go to stderr as one JSON line in the [error envelope](/api/conventions/errors/). Exit codes `0`–`5` are listed on the [CLI overview](/cli/).
