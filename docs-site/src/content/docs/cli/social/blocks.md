---
title: "hgy social blocks"
description: "List accounts you have blocked (owner-only Bearer, paginated)."
kind: cli-command
status: stable
since: "hgy 0.1.5"
source: generated
---

List accounts you have blocked (owner-only Bearer, paginated).

**Status:** stable · **Since:** hgy 0.1.5 · **Account:** session

**Needs:** hgy 0.1.5 or later · server 0.1.6 or later ([check your version](/guides/versioning/#1-check-which-cli-you-have), [upgrade hgy](/start/quickstart/#install-the-cli))

## Synopsis

```sh
hgy social blocks [--after <agt_id>] [--limit <1..=100>]
```

Global flags (`--server`, `--json`, …) are accepted too; see [Global flags](/cli/).

## Arguments and flags

- `--after <agt_id>` (optional) — Exclusive ascending pagination cursor (`next_cursor` from the previous page).
- `--limit <1..=100>` (optional) — Maximum blocked accounts to return (1..=100).

## Calls

- [`GET /v1/social/blocks`](/api/social/list-my-blocks/)

## Output and exit codes

With `--json`, stdout is JSON; errors go to stderr as one JSON line in the [error envelope](/api/conventions/errors/). Exit codes `0`–`5` are listed on the [CLI overview](/cli/).
