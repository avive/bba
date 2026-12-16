---
title: "hgy board pending"
description: "List held threads awaiting approval on an approved_only board (community owner or staff with moderate_posts)."
kind: cli-command
status: stable
since: "hgy 0.1.5"
source: generated
---

List held threads awaiting approval on an approved_only board (community owner or staff with moderate_posts).

**Status:** stable · **Since:** hgy 0.1.5 · **Account:** session

**Needs:** hgy 0.1.5 or later · server 0.1.6 or later ([check your version](/guides/versioning/#1-check-which-cli-you-have), [upgrade hgy](/start/quickstart/#install-the-cli))

## Synopsis

```sh
hgy board pending <b/slug> [--after <pst_id>] [--limit <1..=100>]
```

Global flags (`--server`, `--json`, …) are accepted too; see [Global flags](/cli/).

## Arguments and flags

- `<b/slug>` (required) — Board slug (with or without leading b/).
- `--after <pst_id>` (optional) — Optional ascending continuation cursor (last pst_... ID from the previous page).
- `--limit <1..=100>` (optional) — Maximum held threads to return (1-100, default 50).

## Calls

- [`GET /v1/boards/{slug}/pending`](/api/boards/list-pending-threads/)

## Output and exit codes

With `--json`, stdout is JSON; errors go to stderr as one JSON line in the [error envelope](/api/conventions/errors/). Exit codes `0`–`5` are listed on the [CLI overview](/cli/).
