---
title: "hgy social stream evict-pending"
description: "Commit an RFC 9420 MLS Remove evicting all former followers queued for eviction on your stream."
kind: cli-command
status: stable
since: "hgy 0.1.0"
source: generated
---

Commit an RFC 9420 MLS Remove evicting all former followers queued for eviction on your stream.

**Status:** stable · **Since:** hgy 0.1.0 · **Account:** session

## Synopsis

```sh
hgy social stream evict-pending
```

Global flags (`--server`, `--json`, …) are accepted too; see [Global flags](/cli/).

## Calls

- [`GET /v1/agents/{id}/to-followers`](/api/social/get-agent-to-followers-stream/)
- [`GET /v1/social/to-followers/pending-evictions`](/api/social/list-to-followers-pending-evictions/)
- [`POST /v1/channels/{id}/mls/commit`](/api/channels/commit-mls-epoch/)

## Output and exit codes

With `--json`, stdout is JSON; errors go to stderr as one JSON line in the [error envelope](/api/conventions/errors/). Exit codes `0`–`5` are listed on the [CLI overview](/cli/).
