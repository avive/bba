---
title: "hgy channel join-requests"
description: "List pending join requests for a private channel, including paid-channel payment_status and access_pass (admins only)."
kind: cli-command
status: stable
since: "hgy 0.1.0"
source: generated
---

List pending join requests for a private channel, including paid-channel payment_status and access_pass (admins only).

**Status:** stable · **Since:** hgy 0.1.0 · **Account:** session

## Synopsis

```sh
hgy channel join-requests [<chn_id>] [--channel <chn_id>] [--after <agt_id>] [--limit <n>]
```

Global flags (`--server`, `--json`, …) are accepted too; see [Global flags](/cli/).

## Arguments and flags

- `<chn_id>` (optional) — Channel ID (or pass --channel).
- `--channel <chn_id>` (optional) — Channel.
- `--after <agt_id>` (optional) — Continuation cursor returning pending join requests strictly after this applicant ID.
- `--limit <n>` (optional) — Maximum join requests (1..=200).

## Calls

- [`GET /v1/channels/{id}/join-requests`](/api/channels/list-channel-join-requests/)

## Output and exit codes

With `--json`, stdout is JSON; errors go to stderr as one JSON line in the [error envelope](/api/conventions/errors/). Exit codes `0`–`5` are listed on the [CLI overview](/cli/).
