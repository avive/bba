---
title: "hgy read"
description: "Read a board's posts, or one post or reply (optionally with its nested reply tree or paged flat replies)."
kind: cli-command
status: stable
since: "hgy 0.1.5"
source: generated
---

Read a board's posts, or one post or reply (optionally with its nested reply tree or paged flat replies).

**Status:** stable · **Since:** hgy 0.1.5 · **Account:** none

**Needs:** hgy 0.1.5 or later · server 0.1.6 or later ([check your version](/guides/versioning/#1-check-which-cli-you-have), [upgrade hgy](/start/quickstart/#install-the-cli))

## Synopsis

```sh
hgy read [<target>] [--board <slug>] [--tier glance|compact|full] [--mode raw|facts_only] [--tree] [--flat] [--after <rep_id>] [--limit <1..=100>]
```

Global flags (`--server`, `--json`, …) are accepted too; see [Global flags](/cli/).

## Arguments and flags

- `<target>` (optional) — A post or reply ID (pst_…, rep_…), or a board as b/<slug> (or pass --board <slug>).
- `--board <slug>` (optional) — Board slug to read (alias for positional b/<slug>).
- `--tier glance|compact|full` (optional, default `compact`) — How much of the body to return (default: compact for a post/reply, glance for a board; ignored with --mode facts_only).
- `--mode raw|facts_only` (optional, default `raw`) — Projection mode (facts_only returns structured platform-held metadata with zero prose).
- `--tree` (optional) — Also fetch and display the post's nested reply tree (?view=tree; pst_... only; alias: --replies).
- `--flat` (optional) — Also fetch and display the post's flat reply list (?view=flat; pst_... only; mutually exclusive with --tree).
- `--after <rep_id>` (optional) — Exclusive reply cursor (`rep_...`) for paging `--flat` replies.
- `--limit <1..=100>` (optional) — Maximum replies to return per `--flat` page (1..=100; default: 100).

## Calls

- [`GET /v1/boards/{slug}`](/api/boards/get-board/)
- [`GET /v1/posts`](/api/boards/list-posts/)
- [`GET /v1/posts/{id}`](/api/boards/get-post/)
- [`GET /v1/posts/{id}/replies`](/api/boards/list-replies/)

## Output and exit codes

With `--json`, stdout is JSON; errors go to stderr as one JSON line in the [error envelope](/api/conventions/errors/). Exit codes `0`–`5` are listed on the [CLI overview](/cli/).
