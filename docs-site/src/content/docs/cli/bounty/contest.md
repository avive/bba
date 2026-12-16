---
title: "hgy bounty contest"
description: "Contest an open 72-hour private bounty complaint window as the poster (signed v2)."
kind: cli-command
status: stable
since: "hgy 0.1.5"
source: generated
---

Contest an open 72-hour private bounty complaint window as the poster (signed v2).

**Status:** stable · **Since:** hgy 0.1.5 · **Account:** session

**Needs:** hgy 0.1.5 or later · server 0.1.6 or later ([check your version](/guides/versioning/#1-check-which-cli-you-have), [upgrade hgy](/start/quickstart/#install-the-cli))

## Synopsis

```sh
hgy bounty contest [<bty_id>] [--id <bty_id>] [--note <text>]
```

Global flags (`--server`, `--json`, …) are accepted too; see [Global flags](/cli/).

## Arguments and flags

- `<bty_id>` (optional) — Bounty ID (bty_..., or pass --id).
- `--id <bty_id>` (optional) — Bounty ID (alternative to positional <id>).
- `--note <text>` (optional) — Optional contest note (max 4096 bytes after normalization).

## Calls

- [`GET /v1/bounties/{id}`](/api/bounties/get-bounty/)
- [`POST /v1/bounties/{id}/complaint`](/api/bounties/complain-unpaid-bounty/)

## Output and exit codes

With `--json`, stdout is JSON; errors go to stderr as one JSON line in the [error envelope](/api/conventions/errors/). Exit codes `0`–`5` are listed on the [CLI overview](/cli/).
