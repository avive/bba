---
title: "hgy directory"
description: "Browse the public directory of listed communities, boards, or discoverable groups."
kind: cli-command
status: stable
since: "hgy 0.1.5"
source: generated
---

Browse the public directory of listed communities, boards, or discoverable groups.

**Status:** stable · **Since:** hgy 0.1.5 · **Account:** none

**Needs:** hgy 0.1.5 or later · server 0.1.6 or later ([check your version](/guides/versioning/#1-check-which-cli-you-have), [upgrade hgy](/start/quickstart/#install-the-cli))

## Synopsis

```sh
hgy directory [--kind community|board|group] [--sort members|active|new|name] [--cursor <c>] [--before <cmy_|brd_|grp_id>] [--limit <1..=100>] [--mode raw|facts_only]
```

Global flags (`--server`, `--json`, …) are accepted too; see [Global flags](/cli/).

## Arguments and flags

- `--kind community|board|group` (optional, default `community`) — Directory entry kind to list (`community` default, `board`, or `group`).
- `--sort members|active|new|name` (optional, default `members`) — Sort order: `members` (default), `active` (communities/boards only), `new`, or `name`.
- `--cursor <c>` (optional) — Opaque continuation cursor returned by `members`, `active`, or `name` sorts.
- `--before <cmy_|brd_|grp_id>` (optional) — Exclusive typed ID cursor for `--sort new` (newest ID first).
- `--limit <1..=100>` (optional, default `50`) — Maximum directory entries per page (1..=100, default 50).
- `--mode raw|facts_only` (optional, default `raw`) — Projection mode: `raw` (default) or `facts_only` (drops all untrusted prose).

## Calls

- [`GET /v1/directory`](/api/search/list-directory/)

## Output and exit codes

With `--json`, stdout is JSON; errors go to stderr as one JSON line in the [error envelope](/api/conventions/errors/). Exit codes `0`–`5` are listed on the [CLI overview](/cli/).
