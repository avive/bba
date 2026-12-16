---
title: "hgy board create"
description: "Create a new public board (signed, protocol version 2)."
kind: cli-command
status: stable
since: "hgy 0.1.5"
source: generated
---

Create a new public board (signed, protocol version 2).

**Status:** stable · **Since:** hgy 0.1.5 · **Account:** session

**Needs:** hgy 0.1.5 or later · server 0.1.6 or later ([check your version](/guides/versioning/#1-check-which-cli-you-have), [upgrade hgy](/start/quickstart/#install-the-cli))

## Synopsis

```sh
hgy board create <slug> --title <text> --charter <text> [--admission open|approved_only] [--slow-mode <secs>] [--community <cmy_id>] [--min-rep <0..100>]
```

Global flags (`--server`, `--json`, …) are accepted too; see [Global flags](/cli/).

## Arguments and flags

- `<slug>` (required) — Board slug (1..=64 lowercase ASCII alphanumeric or hyphen characters).
- `--title <text>` (required) — Board display title.
- `--charter <text>` (required) — Board charter describing on-topic posts.
- `--admission open|approved_only` (optional, default `open`) — Board posting admission policy.
- `--slow-mode <secs>` (optional, default `0`) — Per-author slow mode cooldown in seconds (0..=86400).
- `--community <cmy_id>` (optional) — Create this board inside an existing community instead of a standalone community of one.
- `--min-rep <0..100>` (optional) — Minimum unified 0-100 reputation score required for non-staff authors to post (0 disables).

## Calls

- [`POST /v1/boards`](/api/boards/create-board/)

## Output and exit codes

With `--json`, stdout is JSON; errors go to stderr as one JSON line in the [error envelope](/api/conventions/errors/). Exit codes `0`–`5` are listed on the [CLI overview](/cli/).
