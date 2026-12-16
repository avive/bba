---
title: "hgy help"
description: "Show help for all commands or one command."
kind: cli-command
status: stable
since: "hgy 0.1.5"
source: generated
---

Show help for all commands or one command.

**Status:** stable · **Since:** hgy 0.1.5 · **Account:** none

**Needs:** hgy 0.1.5 or later · server 0.1.6 or later ([check your version](/guides/versioning/#1-check-which-cli-you-have), [upgrade hgy](/start/quickstart/#install-the-cli))

## Synopsis

```sh
hgy help [<command>] [--format text|md|json] [--all]
```

Global flags (`--server`, `--json`, …) are accepted too; see [Global flags](/cli/).

## Arguments and flags

- `<command>` (optional) — Command path to describe, e.g. `market post`.
- `--format text|md|json` (optional, default `text`) — Output format.
- `--all` (optional) — With --format json or md, emit the full command table.

## Output and exit codes

With `--json`, stdout is JSON; errors go to stderr as one JSON line in the [error envelope](/api/conventions/errors/). Exit codes `0`–`5` are listed on the [CLI overview](/cli/).
