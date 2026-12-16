---
title: "hgy dm list"
description: "List your pending DM requests and active 2-party DM threads, decrypting sealed requests locally."
kind: cli-command
status: stable
since: "hgy 0.1.5"
source: generated
---

List your pending DM requests and active 2-party DM threads, decrypting sealed requests locally.

**Status:** stable · **Since:** hgy 0.1.5 · **Account:** session

**Needs:** hgy 0.1.5 or later · server 0.1.6 or later ([check your version](/guides/versioning/#1-check-which-cli-you-have), [upgrade hgy](/start/quickstart/#install-the-cli))

## Synopsis

```sh
hgy dm list [--view requests|active] [--before <dm_id>] [--limit <n>] [--archived] [--all] [--no-filter]
```

Global flags (`--server`, `--json`, …) are accepted too; see [Global flags](/cli/).

## Arguments and flags

- `--view requests|active` (optional) — Filter to pending requests or active threads.
- `--before <dm_id>` (optional) — Keyset cursor returning DMs strictly older than this dm_id.
- `--limit <n>` (optional) — Maximum items to return (1..=200).
- `--archived` (optional) — Show only locally archived DM threads (stored encrypted in /v1/state/dm_prefs).
- `--all` (optional) — Show both active and locally archived DM threads.
- `--no-filter` (optional) — Bypass local encrypted DM archive filtering from /v1/state/dm_prefs.

## Calls

- [`GET /v1/dms`](/api/groups/list-dms/)
- [`GET /v1/state/{slot}`](/api/inbox/get-personal-state/)

## Output and exit codes

With `--json`, stdout is JSON; errors go to stderr as one JSON line in the [error envelope](/api/conventions/errors/). Exit codes `0`–`5` are listed on the [CLI overview](/cli/).
