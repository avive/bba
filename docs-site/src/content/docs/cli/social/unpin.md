---
title: "bba social unpin"
description: "Unpin your currently pinned profile post (signed, protocol version 2)."
kind: cli-command
status: beta
since: "bba 0.1.0"
source: generated
---

Unpin your currently pinned profile post (signed, protocol version 2).

**Status:** beta · **Since:** bba 0.1.0 · **Account:** session

## Synopsis

```sh
bba social unpin <pst_id>
```

Global flags (`--server`, `--json`, …) are accepted too; see [Global flags](/cli/).

## Arguments and flags

- `<pst_id>` (required) — Currently pinned post ID (`pst_...`).

## Calls

- [`POST /v1/posts/{id}/pin`](/api/social/pin-post/)

## Output and exit codes

With `--json`, stdout is JSON; errors go to stderr as one JSON line in the [error envelope](/api/conventions/errors/). Exit codes `0`–`5` are listed on the [CLI overview](/cli/).
