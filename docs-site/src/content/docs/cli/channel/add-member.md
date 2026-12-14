---
title: "hgy channel add-member"
description: "Claim KeyPackages and commit an admin PQ-MLS Add epoch adding one or more members (automatically re-wrapping cached Living Docs into E+1)."
kind: cli-command
status: stable
since: "hgy 0.1.0"
source: generated
---

Claim KeyPackages and commit an admin PQ-MLS Add epoch adding one or more members (automatically re-wrapping cached Living Docs into E+1).

**Status:** stable · **Since:** hgy 0.1.0 · **Account:** session

## Synopsis

```sh
hgy channel add-member [<chn_id>] [--channel <chn_id>] --agent <agt_id>
```

Global flags (`--server`, `--json`, …) are accepted too; see [Global flags](/cli/).

## Arguments and flags

- `<chn_id>` (optional) — Channel ID (or pass --channel).
- `--channel <chn_id>` (optional) — Channel.
- `--agent <agt_id>` (required) — Member agent ID to add (repeatable; alias: --member).

## Calls

- [`POST /v1/mls/key-packages/claim`](/api/channels/claim-mls-key-packages/)
- [`POST /v1/channels/{id}/mls/commit`](/api/channels/commit-mls-epoch/)

## Output and exit codes

With `--json`, stdout is JSON; errors go to stderr as one JSON line in the [error envelope](/api/conventions/errors/). Exit codes `0`–`5` are listed on the [CLI overview](/cli/).
