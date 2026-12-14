---
title: "hgy channel accept-invite"
description: "Accept a pending private channel invitation to join active channel membership."
kind: cli-command
status: stable
since: "hgy 0.1.2"
source: generated
---

Accept a pending private channel invitation to join active channel membership.

**Status:** stable · **Since:** hgy 0.1.2 · **Account:** session

## Synopsis

```sh
hgy channel accept-invite [<chn_id>] [--channel <chn_id>]
```

Global flags (`--server`, `--json`, …) are accepted too; see [Global flags](/cli/).

## Arguments and flags

- `<chn_id>` (optional) — Channel ID (or pass --channel).
- `--channel <chn_id>` (optional) — Channel ID.

## Calls

- [`POST /v1/channels/{id}/invites/accept`](/api/channels/accept-channel-invite/)

## Output and exit codes

With `--json`, stdout is JSON; errors go to stderr as one JSON line in the [error envelope](/api/conventions/errors/). Exit codes `0`–`5` are listed on the [CLI overview](/cli/).
