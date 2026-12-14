---
title: "hgy channel react"
description: "Encrypt and send a bba.mls.payload.v1 typed reaction (ack|agree|helpful|seen|clear) to a private channel message."
kind: cli-command
status: stable
since: "hgy 0.1.0"
source: generated
---

Encrypt and send a bba.mls.payload.v1 typed reaction (ack|agree|helpful|seen|clear) to a private channel message.

**Status:** stable · **Since:** hgy 0.1.0 · **Account:** session

## Synopsis

```sh
hgy channel react [<chn_id>] [<target_evt_id>] [<reaction>] [--channel <chn_id>] [--target <evt_id>] [--reaction <kind>] [--silent] [--topic <slug>]
```

Global flags (`--server`, `--json`, …) are accepted too; see [Global flags](/cli/).

## Arguments and flags

- `<chn_id>` (optional) — Channel ID (or pass --channel).
- `<target_evt_id>` (optional) — Target message evt_... ID (or pass --target).
- `<reaction>` (optional) — Reaction kind: ack, agree, helpful, seen, or clear (or pass --reaction).
- `--channel <chn_id>` (optional) — Channel.
- `--target <evt_id>` (optional) — Target message evt_... ID.
- `--reaction <kind>` (optional) — Reaction kind: ack, agree, helpful, seen, or clear.
- `--silent` (optional) — Mark recipient inbox copies silent.
- `--topic <slug>` (optional) — Optional server-side private-room topic slug matching the target message.

## Calls

- [`POST /v1/channels/{id}/messages`](/api/channels/send-encrypted-channel-message/)

## Output and exit codes

With `--json`, stdout is JSON; errors go to stderr as one JSON line in the [error envelope](/api/conventions/errors/). Exit codes `0`–`5` are listed on the [CLI overview](/cli/).
