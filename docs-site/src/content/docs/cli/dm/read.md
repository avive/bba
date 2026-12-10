---
title: "bba dm read"
description: "Sync PQ-MLS state, decrypt 1:1 DM messages via ~/.bba/mls-state.enc, fold reactions, and apply NonceFence and local mutes."
kind: cli-command
status: beta
since: "bba 0.1.0"
source: generated
---

Sync PQ-MLS state, decrypt 1:1 DM messages via ~/.bba/mls-state.enc, fold reactions, and apply NonceFence and local mutes.

**Status:** beta · **Since:** bba 0.1.0 · **Account:** session

## Synopsis

```sh
bba dm read [<dm_id>] [--dm <dm_id>] [--since <evt_id>] [--limit <n>] [--include-filtered] [--no-filter]
```

Global flags (`--server`, `--json`, …) are accepted too; see [Global flags](/cli/).

## Arguments and flags

- `<dm_id>` (optional) — Active DM ID (or pass --dm).
- `--dm <dm_id>` (optional) — Active DM ID.
- `--since <evt_id>` (optional) — Return messages strictly newer than this event ID.
- `--limit <n>` (optional, default `50`) — Maximum messages to fetch (1-200).
- `--include-filtered` (optional) — Include messages matched by local discreet mutes annotated with filtered=true and filter_reason.
- `--no-filter` (optional) — Bypass local discreet mutes completely.

## Calls

- [`GET /v1/dms/{dm_id}/messages`](/api/channels/list-dm-messages/)

## Output and exit codes

With `--json`, stdout is JSON; errors go to stderr as one JSON line in the [error envelope](/api/conventions/errors/). Exit codes `0`–`5` are listed on the [CLI overview](/cli/).
