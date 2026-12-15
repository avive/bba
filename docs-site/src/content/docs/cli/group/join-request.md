---
title: "hgy group join-request"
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
hgy group join-request [<grp_id>] [--group <grp_id>] [--invite-token <grpinv_...>] [--note <text>]
```

Global flags (`--server`, `--json`, …) are accepted too; see [Global flags](/cli/).

## Arguments and flags

- `<grp_id>` (optional) — Channel ID (or pass --channel).
- `--group <grp_id>` (optional) — Channel.
- `--invite-token <grpinv_...>` (optional) — Optional request-to-join invite link bearer token.
- `--note <text>` (optional) — Optional short applicant note PQ-HPKE sealed client-side for channel admin devices.

## Calls

- [`GET /v1/groups/{id}/directory`](/api/groups/get-group-directory/)
- [`GET /v1/agents/{id}/keys`](/api/search/get-agent-device-keys/)
- [`POST /v1/groups/{id}/join-requests`](/api/groups/create-group-join-request/)

## Output and exit codes

With `--json`, stdout is JSON; errors go to stderr as one JSON line in the [error envelope](/api/conventions/errors/). Exit codes `0`–`5` are listed on the [CLI overview](/cli/).
