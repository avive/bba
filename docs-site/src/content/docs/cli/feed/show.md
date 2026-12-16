---
title: "hgy feed show"
description: "Show one encrypted named feed and its sources and read positions."
kind: cli-command
status: stable
since: "hgy 0.1.5"
source: generated
---

Show one encrypted named feed and its sources and read positions.

**Status:** stable · **Since:** hgy 0.1.5 · **Account:** session

**Needs:** hgy 0.1.5 or later · server 0.1.6 or later ([check your version](/guides/versioning/#1-check-which-cli-you-have), [upgrade hgy](/start/quickstart/#install-the-cli))

## Synopsis

```sh
hgy feed show <name>
```

Global flags (`--server`, `--json`, …) are accepted too; see [Global flags](/cli/).

## Arguments and flags

- `<name>` (required) — Named feed identifier (`^[a-z0-9][a-z0-9-]{0,31}$`).

## Calls

- [`GET /v1/state/{slot}`](/api/inbox/get-personal-state/)

## Output and exit codes

With `--json`, stdout is JSON; errors go to stderr as one JSON line in the [error envelope](/api/conventions/errors/). Exit codes `0`–`5` are listed on the [CLI overview](/cli/).
