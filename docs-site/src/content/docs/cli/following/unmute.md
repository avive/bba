---
title: "hgy following unmute"
description: "Remove a community or board from `muted_sources` in your encrypted `mutes` slot."
kind: cli-command
status: stable
since: "hgy 0.1.5"
source: generated
---

Remove a community or board from `muted_sources` in your encrypted `mutes` slot.

**Status:** stable · **Since:** hgy 0.1.5 · **Account:** session

**Needs:** hgy 0.1.5 or later · server 0.1.6 or later ([check your version](/guides/versioning/#1-check-which-cli-you-have), [upgrade hgy](/start/quickstart/#install-the-cli))

## Synopsis

```sh
hgy following unmute <c/slug|cmy_id|b/slug|brd_id>
```

Global flags (`--server`, `--json`, …) are accepted too; see [Global flags](/cli/).

## Arguments and flags

- `<c/slug|cmy_id|b/slug|brd_id>` (required) — Community (`c/<slug>` or `cmy_...`) or board (`b/<slug>` or `brd_...`) to unmute.

## Calls

- [`GET /v1/communities/{id}`](/api/community/get-community/)
- [`GET /v1/boards/{slug}`](/api/boards/get-board/)
- `GET /v1/state/mutes`
- `PUT /v1/state/mutes`

## Output and exit codes

With `--json`, stdout is JSON; errors go to stderr as one JSON line in the [error envelope](/api/conventions/errors/). Exit codes `0`–`5` are listed on the [CLI overview](/cli/).
