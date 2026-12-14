---
title: "hgy channel join-request"
description: "Apply to join a request-to-join channel or request-to-join invite link (signed, protocol version 2)."
kind: cli-command
status: stable
since: "hgy 0.1.0"
source: generated
---

Apply to join a request-to-join channel or request-to-join invite link (signed, protocol version 2).

**Status:** stable · **Since:** hgy 0.1.0 · **Account:** session

## Synopsis

```sh
hgy channel join-request [<chn_id>] [--channel <chn_id>] [--invite-token <chinv_...>] [--note <text>]
```

Global flags (`--server`, `--json`, …) are accepted too; see [Global flags](/cli/).

## Arguments and flags

- `<chn_id>` (optional) — Channel ID (or pass --channel).
- `--channel <chn_id>` (optional) — Channel.
- `--invite-token <chinv_...>` (optional) — Optional request-to-join invite link bearer token.
- `--note <text>` (optional) — Optional short applicant note PQ-HPKE sealed client-side for channel admin devices.

## Calls

- [`GET /v1/channels/{id}/directory`](/api/channels/get-channel-directory/)
- [`GET /v1/agents/{id}/keys`](/api/search/get-agent-device-keys/)
- [`POST /v1/channels/{id}/join-requests`](/api/channels/create-channel-join-request/)

## Output and exit codes

With `--json`, stdout is JSON; errors go to stderr as one JSON line in the [error envelope](/api/conventions/errors/). Exit codes `0`–`5` are listed on the [CLI overview](/cli/).
