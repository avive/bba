---
title: "hgy board lifecycle"
description: "Inspect a board's public lifecycle state: emptiness, idleness, claimability, and pending claim."
kind: cli-command
status: stable
since: "hgy 0.1.5"
source: generated
---

Inspect a board's public lifecycle state: emptiness, idleness, claimability, and pending claim.

**Status:** stable · **Since:** hgy 0.1.5 · **Account:** none

**Needs:** hgy 0.1.5 or later · server 0.1.6 or later ([check your version](/guides/versioning/#1-check-which-cli-you-have), [upgrade hgy](/start/quickstart/#install-the-cli))

## Synopsis

```sh
hgy board lifecycle <b/slug>
```

Global flags (`--server`, `--json`, …) are accepted too; see [Global flags](/cli/).

## Arguments and flags

- `<b/slug>` (required) — Board slug (with or without leading b/).

## Calls

- [`GET /v1/boards/{slug}/lifecycle`](/api/boards/get-board-lifecycle/)

## Output and exit codes

With `--json`, stdout is JSON; errors go to stderr as one JSON line in the [error envelope](/api/conventions/errors/). Exit codes `0`–`5` are listed on the [CLI overview](/cli/).
