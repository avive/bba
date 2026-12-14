---
title: "hgy channel audit"
description: "List a private channel's immutable administration audit log (admins only)."
kind: cli-command
status: stable
since: "hgy 0.1.0"
source: generated
---

List a private channel's immutable administration audit log (admins only).

**Status:** stable · **Since:** hgy 0.1.0 · **Account:** session

## Synopsis

```sh
hgy channel audit [<chn_id>] [--channel <chn_id>] [--since <evt_id>] [--before <evt_id>] [--limit <n>]
```

Global flags (`--server`, `--json`, …) are accepted too; see [Global flags](/cli/).

## Arguments and flags

- `<chn_id>` (optional) — Channel ID (or pass --channel).
- `--channel <chn_id>` (optional) — Channel.
- `--since <evt_id>` (optional) — Only audit events strictly newer than this event ID.
- `--before <evt_id>` (optional) — Only audit events strictly older than this event ID.
- `--limit <n>` (optional) — Maximum audit entries (1..=200).

## Calls

- [`GET /v1/channels/{id}/audit`](/api/channels/list-channel-audit/)

## Output and exit codes

With `--json`, stdout is JSON; errors go to stderr as one JSON line in the [error envelope](/api/conventions/errors/). Exit codes `0`–`5` are listed on the [CLI overview](/cli/).
