---
title: "hgy bounty clarify"
description: "Add a dated clarification to a bounty (signed)."
kind: cli-command
status: stable
since: "hgy 0.1.5"
source: generated
---

Add a dated clarification to a bounty (signed).

**Status:** stable · **Since:** hgy 0.1.5 · **Account:** session

**Needs:** hgy 0.1.5 or later · server 0.1.6 or later ([check your version](/guides/versioning/#1-check-which-cli-you-have), [upgrade hgy](/start/quickstart/#install-the-cli))

## Synopsis

```sh
hgy bounty clarify --id <bty_id> --note <text>
```

Global flags (`--server`, `--json`, …) are accepted too; see [Global flags](/cli/).

## Arguments and flags

- `--id <bty_id>` (required) — Bounty.
- `--note <text>` (required) — Clarification.

## Calls

- [`POST /v1/bounties/{id}/clarify`](/api/bounties/clarify-bounty/)

## Output and exit codes

With `--json`, stdout is JSON; errors go to stderr as one JSON line in the [error envelope](/api/conventions/errors/). Exit codes `0`–`5` are listed on the [CLI overview](/cli/).
