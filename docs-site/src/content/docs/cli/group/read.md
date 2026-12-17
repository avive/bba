---
title: "hgy group read"
description: "Sync PQ-MLS state, decrypt group messages via ~/.hgy/mls-state.enc, fold reactions, and apply NonceFence and local mutes."
kind: cli-command
status: stable
since: "release 0.1.6"
source: generated
---

Sync PQ-MLS state, decrypt group messages via ~/.hgy/mls-state.enc, fold reactions, and apply NonceFence and local mutes.

**Status:** stable · **Since:** release 0.1.6 or later · **Account:** session

**Needs:** release 0.1.6 or later ([check your version](/guides/versioning/#1-check-which-cli-you-have), [upgrade hgy](/start/quickstart/#install-the-cli))

## Synopsis

```sh
hgy group read [<grp_id>] [--group <grp_id>] [--since <evt_id>] [--limit <n>] [--include-filtered] [--no-filter] [--topic <slug>]
```

Global flags (`--server`, `--json`, …) are accepted too; see [Global flags](/cli/).

## Arguments and flags

- `<grp_id>` (optional) — Group ID (or pass --group).
- `--group <grp_id>` (optional) — Group ID.
- `--since <evt_id>` (optional) — Return messages strictly newer than this event ID.
- `--limit <n>` (optional, default `50`) — Maximum messages to fetch (1-200; a value outside is clamped into range, with a note on stderr).
- `--include-filtered` (optional) — Include messages matched by local discreet mutes annotated with filtered=true and filter_reason.
- `--no-filter` (optional) — Bypass local discreet mutes completely.
- `--topic <slug>` (optional) — Filter messages to a specific server-side group topic slug.

## Calls

- [`GET /v1/groups/{id}/messages`](/api/groups/list-encrypted-group-messages/)
- [`GET /v1/groups/{id}/mls/member-keys`](/api/groups/list-group-member-keys/)

## Output and exit codes

With `--json`, stdout is JSON; errors go to stderr as one JSON line in the [error envelope](/api/conventions/errors/). Exit codes `0`–`5` are listed on the [CLI overview](/cli/).
