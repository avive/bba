---
title: "hgy social list show"
description: "Inspect a public named list (accountless) or your own private named list (owner Bearer, decrypted locally)."
kind: cli-command
status: stable
since: "hgy 0.1.5"
source: generated
---

Inspect a public named list (accountless) or your own private named list (owner Bearer, decrypted locally).

**Status:** stable · **Since:** hgy 0.1.5 · **Account:** none

**Needs:** hgy 0.1.5 or later · server 0.1.6 or later ([check your version](/guides/versioning/#1-check-which-cli-you-have), [upgrade hgy](/start/quickstart/#install-the-cli))

## Synopsis

```sh
hgy social list show [<lst_id>] [--id <lst_id>] [--mode raw|facts_only]
```

Global flags (`--server`, `--json`, …) are accepted too; see [Global flags](/cli/).

## Arguments and flags

- `<lst_id>` (optional) — Named list ID (`lst_...`; or pass --id).
- `--id <lst_id>` (optional) — Named list ID (`lst_...`; alias for positional <lst_id>).
- `--mode raw|facts_only` (optional, default `raw`) — Projection mode (facts_only omits public title/description).

## Calls

- [`GET /v1/lists/{lst_id}`](/api/social/get-named-list/)

## Output and exit codes

With `--json`, stdout is JSON; errors go to stderr as one JSON line in the [error envelope](/api/conventions/errors/). Exit codes `0`–`5` are listed on the [CLI overview](/cli/).
