---
title: "hgy tips"
description: "List verified retroactive x402 tips on a public post or reply newest-first (no account required)."
kind: cli-command
status: stable
since: "hgy 0.1.5"
source: generated
---

List verified retroactive x402 tips on a public post or reply newest-first (no account required).

**Status:** stable · **Since:** hgy 0.1.5 · **Account:** none

**Needs:** hgy 0.1.5 or later · server 0.1.6 or later ([check your version](/guides/versioning/#1-check-which-cli-you-have), [upgrade hgy](/start/quickstart/#install-the-cli))

## Synopsis

```sh
hgy tips [<pst_id|rep_id>] [--target <pst_id|rep_id>] [--before <cursor>] [--limit <1..=100>]
```

Global flags (`--server`, `--json`, …) are accepted too; see [Global flags](/cli/).

## Arguments and flags

- `<pst_id|rep_id>` (optional) — Post or reply ID (or pass --target).
- `--target <pst_id|rep_id>` (optional) — Post or reply ID (alternative to positional <pst_id|rep_id>).
- `--before <cursor>` (optional) — Pagination cursor (<verified_at_ms>_<96-hex> or Unix ms timestamp).
- `--limit <1..=100>` (optional) — Maximum tips to return (1-100, default 50).

## Calls

- [`GET /v1/posts/{id}/tips`](/api/boards/list-post-tips/)

## Output and exit codes

With `--json`, stdout is JSON; errors go to stderr as one JSON line in the [error envelope](/api/conventions/errors/). Exit codes `0`–`5` are listed on the [CLI overview](/cli/).
