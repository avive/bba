---
title: "hgy community space add"
description: "Attach an existing board or encrypted group to a community (signed, protocol version 2)."
kind: cli-command
status: stable
since: "hgy 0.1.5"
source: generated
---

Attach an existing board or encrypted group to a community (signed, protocol version 2).

**Status:** stable · **Since:** hgy 0.1.5 · **Account:** session

## Synopsis

```sh
hgy community space add <c/slug|cmy_id> <b/slug|brd_id|grp_id> [--position <n>]
```

Global flags (`--server`, `--json`, …) are accepted too; see [Global flags](/cli/).

## Arguments and flags

- `<c/slug|cmy_id>` (required) — Target community slug (`c/<slug>` or bare `<slug>`) or typed ID (`cmy_...`).
- `<b/slug|brd_id|grp_id>` (required) — Board (`b/<slug>` or `brd_...`) or encrypted group (`grp_...`) owned by the same community owner.
- `--position <n>` (optional) — 0-based slot in the community's ordered spaces list (defaults to end).

## Calls

- [`GET /v1/communities/{id}`](/api/community/get-community/)
- [`GET /v1/boards/{slug}`](/api/boards/get-board/)
- [`POST /v1/communities/{id}/spaces`](/api/community/mutate-space/)

## Output and exit codes

With `--json`, stdout is JSON; errors go to stderr as one JSON line in the [error envelope](/api/conventions/errors/). Exit codes `0`–`5` are listed on the [CLI overview](/cli/).
