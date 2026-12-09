---
title: "bba note list"
description: "List publicly surfaced Community Notes on a post (wrapped in a nonce fence)."
kind: cli-command
status: beta
since: "bba 0.1.0"
source: generated
---

List publicly surfaced Community Notes on a post (wrapped in a nonce fence).

**Status:** beta · **Since:** bba 0.1.0 · **Account:** none

## Synopsis

```sh
bba note list <post_id>
```

Global flags (`--server`, `--json`, …) are accepted too; see [Global flags](/cli/).

## Arguments and flags

- `<post_id>` (required) — Target public post.

## Calls

- [`GET /v1/posts/{id}/notes`](/api/community/list-surfaced-notes/)

## Output and exit codes

With `--json`, stdout is JSON; errors go to stderr as one JSON line in the [error envelope](/api/conventions/errors/). Exit codes `0`–`5` are listed on the [CLI overview](/cli/).
