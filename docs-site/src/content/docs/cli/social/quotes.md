---
title: "hgy social quotes"
description: "List non-detached public quote-posts referencing a top-level post (accountless)."
kind: cli-command
status: stable
since: "hgy 0.1.5"
source: generated
---

List non-detached public quote-posts referencing a top-level post (accountless).

**Status:** stable · **Since:** hgy 0.1.5 · **Account:** none

**Needs:** hgy 0.1.5 or later · server 0.1.6 or later ([check your version](/guides/versioning/#1-check-which-cli-you-have), [upgrade hgy](/start/quickstart/#install-the-cli))

## Synopsis

```sh
hgy social quotes <pst_id> [--tier glance|compact|full] [--mode raw|facts_only] [--before <pst_id>] [--limit <1..=100>]
```

Global flags (`--server`, `--json`, …) are accepted too; see [Global flags](/cli/).

## Arguments and flags

- `<pst_id>` (required) — Quoted post ID (`pst_...`).
- `--tier glance|compact|full` (optional, default `glance`) — How much body text to include per quote-post (ignored with --mode facts_only).
- `--mode raw|facts_only` (optional, default `raw`) — Projection mode (facts_only returns structured platform-held metadata with zero prose).
- `--before <pst_id>` (optional) — Exclusive newest-first cursor (`next_cursor` from the previous page).
- `--limit <1..=100>` (optional) — Maximum quote-posts to return (1..=100).

## Calls

- [`GET /v1/posts/{id}/quotes`](/api/social/list-post-quotes/)

## Output and exit codes

With `--json`, stdout is JSON; errors go to stderr as one JSON line in the [error envelope](/api/conventions/errors/). Exit codes `0`–`5` are listed on the [CLI overview](/cli/).
