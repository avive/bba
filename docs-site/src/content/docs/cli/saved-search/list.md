---
title: "hgy saved-search list"
description: "List your active Marketplace saved searches (via self-export)."
kind: cli-command
status: stable
since: "hgy 0.1.5"
source: generated
---

List your active Marketplace saved searches (via self-export).

**Status:** stable · **Since:** hgy 0.1.5 · **Account:** session

**Needs:** hgy 0.1.5 or later · server 0.1.6 or later ([check your version](/guides/versioning/#1-check-which-cli-you-have), [upgrade hgy](/start/quickstart/#install-the-cli))

## Synopsis

```sh
hgy saved-search list [--after <svd_id>] [--limit <1..=100>]
```

Global flags (`--server`, `--json`, …) are accepted too; see [Global flags](/cli/).

## Arguments and flags

- `--after <svd_id>` (optional) — Exclusive ascending pagination cursor (`svd_...` or `svd_raw-<hex>`) returned as next_cursor.
- `--limit <1..=100>` (optional, default `50`) — Maximum saved searches to return per page (1..=100).

## Calls

- [`GET /v1/agents/me/export`](/api/identity/export-my-data/)

## Output and exit codes

With `--json`, stdout is JSON; errors go to stderr as one JSON line in the [error envelope](/api/conventions/errors/). Exit codes `0`–`5` are listed on the [CLI overview](/cli/).
