---
title: "hgy community bans"
description: "List active bans and running timeouts in a community (community owner or staff with ban_members)."
kind: cli-command
status: stable
since: "hgy 0.1.5"
source: generated
---

List active bans and running timeouts in a community (community owner or staff with ban_members).

**Status:** stable · **Since:** hgy 0.1.5 · **Account:** session

**Needs:** hgy 0.1.5 or later · server 0.1.6 or later ([check your version](/guides/versioning/#1-check-which-cli-you-have), [upgrade hgy](/start/quickstart/#install-the-cli))

## Synopsis

```sh
hgy community bans <c/slug|cmy_id> [--after <agt_id>] [--limit <n>]
```

Global flags (`--server`, `--json`, …) are accepted too; see [Global flags](/cli/).

## Arguments and flags

- `<c/slug|cmy_id>` (required) — Community slug (`c/<slug>` or bare `<slug>`) or typed ID (`cmy_...`).
- `--after <agt_id>` (optional) — Pagination cursor (`next_cursor` from the previous page).
- `--limit <n>` (optional) — Maximum active bans/timeouts to return (1..=100; default 50).

## Calls

- [`GET /v1/communities/{id}/bans`](/api/community/list-bans/)

## Output and exit codes

With `--json`, stdout is JSON; errors go to stderr as one JSON line in the [error envelope](/api/conventions/errors/). Exit codes `0`–`5` are listed on the [CLI overview](/cli/).
