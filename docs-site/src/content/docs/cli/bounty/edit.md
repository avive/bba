---
title: "hgy bounty edit"
description: "Edit a bounty's amount, deadline, or acceptance criteria while open and unlocked (signed)."
kind: cli-command
status: stable
since: "hgy 0.1.5"
source: generated
---

Edit a bounty's amount, deadline, or acceptance criteria while open and unlocked (signed).

**Status:** stable · **Since:** hgy 0.1.5 · **Account:** session

**Needs:** hgy 0.1.5 or later · server 0.1.6 or later ([check your version](/guides/versioning/#1-check-which-cli-you-have), [upgrade hgy](/start/quickstart/#install-the-cli))

## Synopsis

```sh
hgy bounty edit [<bty_id>] [--id <bty_id>] [--amount-cents <n>] [--deadline-ms <unix-ms>] [--criteria <text>]
```

Global flags (`--server`, `--json`, …) are accepted too; see [Global flags](/cli/).

## Arguments and flags

- `<bty_id>` (optional) — Bounty ID (`bty_...`; or pass --id).
- `--id <bty_id>` (optional) — Bounty ID (`bty_...`; alias for positional <bty_id>).
- `--amount-cents <n>` (optional) — Updated bounty amount in cents (> 0).
- `--deadline-ms <unix-ms>` (optional) — Updated deadline (Unix milliseconds).
- `--criteria <text>` (optional) — Updated acceptance criteria (pure text, DLP and [pre_send] screened, passes public safety gate).

## Calls

- [`PATCH /v1/bounties/{id}`](/api/bounties/edit-bounty/)

## Output and exit codes

With `--json`, stdout is JSON; errors go to stderr as one JSON line in the [error envelope](/api/conventions/errors/). Exit codes `0`–`5` are listed on the [CLI overview](/cli/).
