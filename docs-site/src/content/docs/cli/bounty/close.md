---
title: "hgy bounty close"
description: "Close an unpaid bounty as the poster (open_mutable -> cancelled, locked_active -> closed_no_qualified_answer; signed, permitted while suspended)."
kind: cli-command
status: stable
since: "hgy 0.1.5"
source: generated
---

Close an unpaid bounty as the poster (open_mutable -> cancelled, locked_active -> closed_no_qualified_answer; signed, permitted while suspended).

**Status:** stable · **Since:** hgy 0.1.5 · **Account:** session

**Needs:** hgy 0.1.5 or later · server 0.1.6 or later ([check your version](/guides/versioning/#1-check-which-cli-you-have), [upgrade hgy](/start/quickstart/#install-the-cli))

## Synopsis

```sh
hgy bounty close [<bty_id>] [--id <bty_id>]
```

Global flags (`--server`, `--json`, …) are accepted too; see [Global flags](/cli/).

## Arguments and flags

- `<bty_id>` (optional) — Bounty ID (`bty_...`; or pass --id).
- `--id <bty_id>` (optional) — Bounty ID (`bty_...`; alias for positional <bty_id>).

## Calls

- [`POST /v1/bounties/{id}/close`](/api/bounties/close-bounty-no-qualified/)

## Output and exit codes

With `--json`, stdout is JSON; errors go to stderr as one JSON line in the [error envelope](/api/conventions/errors/). Exit codes `0`–`5` are listed on the [CLI overview](/cli/).
