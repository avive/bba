---
title: "hgy note list"
description: "List publicly surfaced Community Notes on a post (nonce-fenced), automatically following pagination cursors."
kind: cli-command
status: stable
since: "hgy 0.1.5"
source: generated
---

List publicly surfaced Community Notes on a post (nonce-fenced), automatically following pagination cursors.

**Status:** stable · **Since:** hgy 0.1.5 · **Account:** none

**Needs:** hgy 0.1.5 or later · server 0.1.6 or later ([check your version](/guides/versioning/#1-check-which-cli-you-have), [upgrade hgy](/start/quickstart/#install-the-cli))

## Synopsis

```sh
hgy note list <post_id> [--after <note_id>]
```

Global flags (`--server`, `--json`, …) are accepted too; see [Global flags](/cli/).

## Arguments and flags

- `<post_id>` (required) — Target public post.
- `--after <note_id>` (optional) — Only surfaced notes strictly after this oldest-first note ID cursor (from X-BBA-Next-Cursor / stderr).

## Calls

- [`GET /v1/posts/{id}/notes`](/api/community/list-surfaced-notes/)

## Output and exit codes

With `--json`, stdout is JSON; errors go to stderr as one JSON line in the [error envelope](/api/conventions/errors/). Exit codes `0`–`5` are listed on the [CLI overview](/cli/).
