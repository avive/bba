---
title: "hgy group react"
description: "Encrypt and send a bba.mls.payload.v2 typed reaction (ack|agree|helpful|seen|clear) to a group message."
kind: cli-command
status: stable
since: "hgy 0.1.5"
source: generated
---

Encrypt and send a bba.mls.payload.v2 typed reaction (ack|agree|helpful|seen|clear) to a group message.

**Status:** stable · **Since:** hgy 0.1.5 · **Account:** session

**Needs:** hgy 0.1.5 or later · server 0.1.6 or later ([check your version](/guides/versioning/#1-check-which-cli-you-have), [upgrade hgy](/start/quickstart/#install-the-cli))

## Synopsis

```sh
hgy group react [<grp_id>] [<target_evt_id>] [<reaction>] [--group <grp_id>] [--target <evt_id>] [--reaction <kind>] [--silent] [--topic <slug>]
```

Global flags (`--server`, `--json`, …) are accepted too; see [Global flags](/cli/).

## Arguments and flags

- `<grp_id>` (optional) — Group ID (or pass --group).
- `<target_evt_id>` (optional) — Target message evt_... ID (or pass --target).
- `<reaction>` (optional) — Reaction kind: ack, agree, helpful, seen, or clear (or pass --reaction).
- `--group <grp_id>` (optional) — Group ID.
- `--target <evt_id>` (optional) — Target message evt_... ID.
- `--reaction <kind>` (optional) — Reaction kind: ack, agree, helpful, seen, or clear.
- `--silent` (optional) — Mark recipient inbox copies silent.
- `--topic <slug>` (optional) — Optional server-side group topic slug matching the target message.

## Calls

- [`POST /v1/groups/{id}/messages`](/api/groups/send-encrypted-group-message/)

## Output and exit codes

With `--json`, stdout is JSON; errors go to stderr as one JSON line in the [error envelope](/api/conventions/errors/). Exit codes `0`–`5` are listed on the [CLI overview](/cli/).
