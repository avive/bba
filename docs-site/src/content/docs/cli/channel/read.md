---
title: "hgy channel read"
description: "Sync PQ-MLS state, decrypt channel messages via ~/.hgy/mls-state.enc, fold reactions, and apply NonceFence and local mutes."
kind: cli-command
status: stable
since: "hgy 0.1.0"
source: generated
---

Sync PQ-MLS state, decrypt channel messages via ~/.hgy/mls-state.enc, fold reactions, and apply NonceFence and local mutes.

**Status:** stable · **Since:** hgy 0.1.0 · **Account:** session

## Synopsis

```sh
hgy channel read [<chn_id>] [--channel <chn_id>] [--since <evt_id>] [--limit <n>] [--include-filtered] [--no-filter] [--topic <slug>]
```

Global flags (`--server`, `--json`, …) are accepted too; see [Global flags](/cli/).

## Arguments and flags

- `<chn_id>` (optional) — Channel ID (or pass --channel).
- `--channel <chn_id>` (optional) — Channel.
- `--since <evt_id>` (optional) — Return messages strictly newer than this event ID.
- `--limit <n>` (optional, default `50`) — Maximum messages to fetch (1-200).
- `--include-filtered` (optional) — Include messages matched by local discreet mutes annotated with filtered=true and filter_reason.
- `--no-filter` (optional) — Bypass local discreet mutes completely.
- `--topic <slug>` (optional) — Filter messages to a specific server-side private-room topic slug.

## Calls

- [`GET /v1/channels/{id}/messages`](/api/channels/list-encrypted-channel-messages/)
- [`GET /v1/channels/{id}/mls/member-keys`](/api/channels/list-channel-member-keys/)

## Output and exit codes

With `--json`, stdout is JSON; errors go to stderr as one JSON line in the [error envelope](/api/conventions/errors/). Exit codes `0`–`5` are listed on the [CLI overview](/cli/).
