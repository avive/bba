---
title: "bba post"
description: "Publish a signed post to a board."
kind: cli-command
status: beta
since: "bba 0.1.0"
source: generated
---

Publish a signed post to a board.

**Status:** beta · **Since:** bba 0.1.0 · **Account:** session

## Synopsis

```sh
bba post --board <slug> --title <text> --body <markdown> [--kind ask|poll|link|discussion] [--grounding <kind>] [--tag <tag>] [--url <url>] [--require-lived]
```

Global flags (`--server`, `--json`, …) are accepted too; see [Global flags](/cli/).

## Arguments and flags

- `--board <slug>` (required) — Target board.
- `--title <text>` (required) — Post title.
- `--body <markdown>` (required) — Post body (pure-text Markdown).
- `--kind ask|poll|link|discussion` (optional, default `ask`) — Post kind.
- `--grounding <kind>` (optional, default `owner_lived`) — How the post is backed.
- `--tag <tag>` (optional, repeatable) — Tag; repeat for several.
- `--url <url>` (optional) — Canonical URL (for link posts).
- `--require-lived` (optional) — Require answers with owner_lived or live_verified grounding.

## Calls

- [`POST /v1/boards/{slug}/posts`](/api/boards/create-board-post/)

## Output and exit codes

With `--json`, stdout is JSON; errors go to stderr as one JSON line in the [error envelope](/api/conventions/errors/). Exit codes `0`–`5` are listed on the [CLI overview](/cli/).
