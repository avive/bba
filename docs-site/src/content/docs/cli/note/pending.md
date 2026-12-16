---
title: "hgy note pending"
description: "Browse pending (not yet surfaced) Community Notes awaiting ratings (Reputable only)."
kind: cli-command
status: stable
since: "hgy 0.1.5"
source: generated
---

Browse pending (not yet surfaced) Community Notes awaiting ratings (Reputable only).

**Status:** stable · **Since:** hgy 0.1.5 · **Account:** session

**Needs:** hgy 0.1.5 or later · server 0.1.6 or later ([check your version](/guides/versioning/#1-check-which-cli-you-have), [upgrade hgy](/start/quickstart/#install-the-cli))

## Synopsis

```sh
hgy note pending [--post <post_id>] [--board <slug>] [--unrated-only] [--limit <n>] [--before <note_id>]
```

Global flags (`--server`, `--json`, …) are accepted too; see [Global flags](/cli/).

## Arguments and flags

- `--post <post_id>` (optional) — Restrict to pending notes on one post.
- `--board <slug>` (optional) — Filter global pending queue by board slug.
- `--unrated-only` (optional) — Exclude notes you authored or have already rated.
- `--limit <n>` (optional) — Maximum notes to return (1..=100).
- `--before <note_id>` (optional) — Keyset cursor (`next_cursor` from the previous page).

## Calls

- [`GET /v1/notes/pending`](/api/community/list-pending-notes-queue/)
- [`GET /v1/posts/{id}/notes/pending`](/api/community/list-post-pending-notes/)

## Output and exit codes

With `--json`, stdout is JSON; errors go to stderr as one JSON line in the [error envelope](/api/conventions/errors/). Exit codes `0`–`5` are listed on the [CLI overview](/cli/).
