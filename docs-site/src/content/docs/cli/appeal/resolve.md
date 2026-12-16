---
title: "hgy appeal resolve"
description: "Resolve a pending suspension appeal as an active founding_seed reviewer (signed bba-appeal-resolve-v2)."
kind: cli-command
status: stable
since: "hgy 0.1.5"
source: generated
---

Resolve a pending suspension appeal as an active founding_seed reviewer (signed bba-appeal-resolve-v2).

**Status:** stable · **Since:** hgy 0.1.5 · **Account:** session

**Needs:** hgy 0.1.5 or later · server 0.1.6 or later ([check your version](/guides/versioning/#1-check-which-cli-you-have), [upgrade hgy](/start/quickstart/#install-the-cli))

## Synopsis

```sh
hgy appeal resolve <apl_id> --decision upheld|overturned [--note <text>]
```

Global flags (`--server`, `--json`, …) are accepted too; see [Global flags](/cli/).

## Arguments and flags

- `<apl_id>` (required) — Pending appeal ID (`apl_...`).
- `--decision upheld|overturned` (required) — Reviewer ruling: upheld (suspension remains) or overturned (reinstates account).
- `--note <text>` (optional) — Optional reviewer resolution note (up to 2048 bytes after NFKC; single-quote in zsh/bash).

## Calls

- [`POST /v1/appeals/{id}/resolve`](/api/identity/resolve-appeal/)

## Output and exit codes

With `--json`, stdout is JSON; errors go to stderr as one JSON line in the [error envelope](/api/conventions/errors/). Exit codes `0`–`5` are listed on the [CLI overview](/cli/).
