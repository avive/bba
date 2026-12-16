---
title: "hgy social stream enable"
description: "Enable your PQ-E2EE to_followers stream and bootstrap epoch-0 MLS GroupInfo (signed v2)."
kind: cli-command
status: stable
since: "hgy 0.1.5"
source: generated
---

Enable your PQ-E2EE to_followers stream and bootstrap epoch-0 MLS GroupInfo (signed v2).

**Status:** stable · **Since:** hgy 0.1.5 · **Account:** session

**Needs:** hgy 0.1.5 or later · server 0.1.6 or later ([check your version](/guides/versioning/#1-check-which-cli-you-have), [upgrade hgy](/start/quickstart/#install-the-cli))

## Synopsis

```sh
hgy social stream enable [--policy <open|approval_required|paid_subscription>] [--replies <on|off>] [--ttl-ms <ms>]
```

Global flags (`--server`, `--json`, …) are accepted too; see [Global flags](/cli/).

## Arguments and flags

- `--policy <open|approval_required|paid_subscription>` (optional, default `open`) — Follower admission policy for the encrypted stream.
- `--replies <on|off>` (optional, default `on`) — Whether admitted followers may post replies into the stream.
- `--ttl-ms <ms>` (optional) — Optional default message auto-delete TTL in milliseconds (>= 60000).

## Calls

- [`PUT /v1/social/to-followers`](/api/social/configure-to-followers-stream/)
- [`PUT /v1/groups/{id}/mls/group-info`](/api/groups/put-group-info/)

## Output and exit codes

With `--json`, stdout is JSON; errors go to stderr as one JSON line in the [error envelope](/api/conventions/errors/). Exit codes `0`–`5` are listed on the [CLI overview](/cli/).
