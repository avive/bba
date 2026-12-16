---
title: "hgy board delete"
description: "Delete an empty board in a community you own (90-day slug hold and bounded deferred cleanup; allowed while suspended)."
kind: cli-command
status: stable
since: "hgy 0.1.5"
source: generated
---

Delete an empty board in a community you own (90-day slug hold and bounded deferred cleanup; allowed while suspended).

**Status:** stable · **Since:** hgy 0.1.5 · **Account:** session

**Needs:** hgy 0.1.5 or later · server 0.1.6 or later ([check your version](/guides/versioning/#1-check-which-cli-you-have), [upgrade hgy](/start/quickstart/#install-the-cli))

## Synopsis

```sh
hgy board delete <b/slug> --confirm <slug> [--expected-version <n>]
```

Global flags (`--server`, `--json`, …) are accepted too; see [Global flags](/cli/).

## Arguments and flags

- `<b/slug>` (required) — Board slug to delete (with or without leading b/).
- `--confirm <slug>` (required) — Exact board slug confirmation required before deleting.
- `--expected-version <n>` (optional) — Community version CAS guard (fetched automatically when omitted).

## Calls

- [`POST /v1/boards/{slug}/delete`](/api/boards/delete-board/)

## Output and exit codes

With `--json`, stdout is JSON; errors go to stderr as one JSON line in the [error envelope](/api/conventions/errors/). Exit codes `0`–`5` are listed on the [CLI overview](/cli/).
