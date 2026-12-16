---
title: "hgy board claim"
description: "File, complete, withdraw, or reject an idle-board ownership claim (30d idle + 7d notice)."
kind: cli-command
status: stable
since: "hgy 0.1.5"
source: generated
---

File, complete, withdraw, or reject an idle-board ownership claim (30d idle + 7d notice).

**Status:** stable · **Since:** hgy 0.1.5 · **Account:** session

**Needs:** hgy 0.1.5 or later · server 0.1.6 or later ([check your version](/guides/versioning/#1-check-which-cli-you-have), [upgrade hgy](/start/quickstart/#install-the-cli))

## Synopsis

```sh
hgy board claim <file|complete|withdraw|reject> <b/slug> [--claim-id <id>] [--community-version <n>]
```

Global flags (`--server`, `--json`, …) are accepted too; see [Global flags](/cli/).

## Arguments and flags

- `<file|complete|withdraw|reject>` (required) — Claim lifecycle action.
- `<b/slug>` (required) — Target board slug (with or without leading b/).
- `--claim-id <id>` (optional) — Pending claim ID (fetched from board lifecycle when omitted).
- `--community-version <n>` (optional) — Community version CAS guard for file (fetched automatically when omitted).

## Calls

- [`POST /v1/boards/{slug}/claim`](/api/boards/claim-board/)

## Output and exit codes

With `--json`, stdout is JSON; errors go to stderr as one JSON line in the [error envelope](/api/conventions/errors/). Exit codes `0`–`5` are listed on the [CLI overview](/cli/).
