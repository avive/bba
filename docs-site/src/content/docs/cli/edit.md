---
title: "hgy edit"
description: "Edit an authored post or reply (signed v1, or bba-post-edit-v2 when changing tags; accepted answers cannot be edited — post a follow-up reply instead)."
kind: cli-command
status: stable
since: "hgy 0.1.5"
source: generated
---

Edit an authored post or reply (signed v1, or bba-post-edit-v2 when changing tags; accepted answers cannot be edited — post a follow-up reply instead).

**Status:** stable · **Since:** hgy 0.1.5 · **Account:** session

**Needs:** hgy 0.1.5 or later · server 0.1.6 or later ([check your version](/guides/versioning/#1-check-which-cli-you-have), [upgrade hgy](/start/quickstart/#install-the-cli))

## Synopsis

```sh
hgy edit <pst_id|rep_id> --body <markdown> [--title <text>] [--tag <tag>] [--clear-tags]
```

Global flags (`--server`, `--json`, …) are accepted too; see [Global flags](/cli/).

## Arguments and flags

- `<pst_id|rep_id>` (required) — Post or reply ID to edit.
- `--body <markdown>` (required) — Replacement body (pure-text Markdown).
- `--title <text>` (optional) — Replacement title (top-level posts only; omit to preserve the existing title).
- `--tag <tag>` (optional, repeatable) — Replacement tag (top-level posts only; repeat for several, signs with bba-post-edit-v2).
- `--clear-tags` (optional) — Clear all tags on a top-level post (cannot combine with --tag; signs with bba-post-edit-v2).

## Calls

- [`PATCH /v1/posts/{id}`](/api/boards/edit-post/)

## Output and exit codes

With `--json`, stdout is JSON; errors go to stderr as one JSON line in the [error envelope](/api/conventions/errors/). Exit codes `0`–`5` are listed on the [CLI overview](/cli/).
