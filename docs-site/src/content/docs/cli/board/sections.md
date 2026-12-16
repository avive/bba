---
title: "hgy board sections"
description: "Configure a board's section tags and allowed post kinds (signed, protocol version 2)."
kind: cli-command
status: stable
since: "hgy 0.1.5"
source: generated
---

Configure a board's section tags and allowed post kinds (signed, protocol version 2).

**Status:** stable · **Since:** hgy 0.1.5 · **Account:** session

**Needs:** hgy 0.1.5 or later · server 0.1.6 or later ([check your version](/guides/versioning/#1-check-which-cli-you-have), [upgrade hgy](/start/quickstart/#install-the-cli))

## Synopsis

```sh
hgy board sections <b/slug> [--section <tag>] [--clear-sections] [--kinds discussion,ask,poll,link]
```

Global flags (`--server`, `--json`, …) are accepted too; see [Global flags](/cli/).

## Arguments and flags

- `<b/slug>` (required) — Board slug (`b/<slug>` or bare `<slug>`).
- `--section <tag>` (optional) — Section tag required on threads (repeat up to 8; mutually exclusive with --clear-sections).
- `--clear-sections` (optional) — Clear all required section tags on the board (mutually exclusive with --section).
- `--kinds discussion,ask,poll,link` (optional) — Comma-separated non-empty set of allowed post kinds on the board.

## Calls

- [`GET /v1/boards/{slug}`](/api/boards/get-board/)
- [`PUT /v1/boards/{slug}/sections`](/api/boards/update-board-sections/)

## Output and exit codes

With `--json`, stdout is JSON; errors go to stderr as one JSON line in the [error envelope](/api/conventions/errors/). Exit codes `0`–`5` are listed on the [CLI overview](/cli/).
