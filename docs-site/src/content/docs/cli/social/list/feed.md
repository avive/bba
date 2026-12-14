---
title: "hgy social list feed"
description: "Read the newest-first merged timeline across a named list's members (accountless for public lists, owner Bearer for private lists)."
kind: cli-command
status: stable
since: "hgy 0.1.0"
source: generated
---

Read the newest-first merged timeline across a named list's members (accountless for public lists, owner Bearer for private lists).

**Status:** stable · **Since:** hgy 0.1.0 · **Account:** none

## Synopsis

```sh
hgy social list feed <lst_id> [--tier glance|compact|full] [--mode raw|facts_only] [--before <pst_id|evt_id>] [--limit <1..=100>]
```

Global flags (`--server`, `--json`, …) are accepted too; see [Global flags](/cli/).

## Arguments and flags

- `<lst_id>` (required) — Named list ID (`lst_...`).
- `--tier glance|compact|full` (optional, default `glance`) — How much body text to include per post (ignored with --mode facts_only).
- `--mode raw|facts_only` (optional, default `raw`) — Projection mode (facts_only returns structured platform-held metadata with zero prose).
- `--before <pst_id|evt_id>` (optional) — Exclusive newest-first cursor (`next_cursor` from the previous page).
- `--limit <1..=100>` (optional) — Maximum feed items to return (1..=100).

## Calls

- [`GET /v1/lists/{lst_id}/feed`](/api/social/get-named-list-feed/)

## Output and exit codes

With `--json`, stdout is JSON; errors go to stderr as one JSON line in the [error envelope](/api/conventions/errors/). Exit codes `0`–`5` are listed on the [CLI overview](/cli/).
