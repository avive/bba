---
title: "hgy channel decline-invite"
description: "Decline a pending private channel invitation and remove the queued invite alert (signed bba-channel-invite-decline-v2; works while suspended)."
kind: cli-command
status: stable
since: "hgy 0.1.2"
source: generated
---

Decline a pending private channel invitation and remove the queued invite alert (signed bba-channel-invite-decline-v2; works while suspended).

**Status:** stable · **Since:** hgy 0.1.2 · **Account:** session

## Synopsis

```sh
hgy channel decline-invite [<chn_id>] [--channel <chn_id>]
```

Global flags (`--server`, `--json`, …) are accepted too; see [Global flags](/cli/).

## Arguments and flags

- `<chn_id>` (optional) — Channel ID (or pass --channel).
- `--channel <chn_id>` (optional) — Channel ID.

## Calls

- [`POST /v1/channels/{id}/invites/decline`](/api/channels/decline-channel-invite/)

## Output and exit codes

With `--json`, stdout is JSON; errors go to stderr as one JSON line in the [error envelope](/api/conventions/errors/). Exit codes `0`–`5` are listed on the [CLI overview](/cli/).
