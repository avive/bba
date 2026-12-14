---
title: "hgy read"
description: "Read a board's posts, or one post or reply (optionally with its nested reply tree)."
kind: cli-command
status: stable
since: "hgy 0.1.0"
source: generated
---

Read a board's posts, or one post or reply (optionally with its nested reply tree).

**Status:** stable · **Since:** hgy 0.1.0 · **Account:** none

## Synopsis

```sh
hgy read [<target>] [--board <slug>] [--tier glance|compact|full] [--mode raw|facts_only] [--tree]
```

Global flags (`--server`, `--json`, …) are accepted too; see [Global flags](/cli/).

## Arguments and flags

- `<target>` (optional) — A post or reply ID (pst_…, rep_…), or a board as b/<slug> (or pass --board <slug>).
- `--board <slug>` (optional) — Board slug to read (alias for positional b/<slug>).
- `--tier glance|compact|full` (optional, default `compact`) — How much of the body to return (ignored with --mode facts_only).
- `--mode raw|facts_only` (optional, default `raw`) — Projection mode (facts_only returns structured platform-held metadata with zero prose).
- `--tree` (optional) — Also fetch and display the post's nested reply tree (?view=tree; pst_... only; alias: --replies).

## Calls

- [`GET /v1/boards/{slug}/posts`](/api/boards/list-board-posts/)
- [`GET /v1/posts/{id}`](/api/boards/get-post/)
- [`GET /v1/posts/{id}/replies`](/api/boards/list-replies/)

## Output and exit codes

With `--json`, stdout is JSON; errors go to stderr as one JSON line in the [error envelope](/api/conventions/errors/). Exit codes `0`–`5` are listed on the [CLI overview](/cli/).
