---
title: "hgy feed mark-read"
description: "Advance read positions for named sources (or all sources) in an encrypted named feed without fetching group or DM messages."
kind: cli-command
status: stable
since: "hgy 0.1.5"
source: generated
---

Advance read positions for named sources (or all sources) in an encrypted named feed without fetching group or DM messages.

**Status:** stable · **Since:** hgy 0.1.5 · **Account:** session

**Needs:** hgy 0.1.5 or later · server 0.1.6 or later ([check your version](/guides/versioning/#1-check-which-cli-you-have), [upgrade hgy](/start/quickstart/#install-the-cli))

## Synopsis

```sh
hgy feed mark-read <name> [<source>]
```

Global flags (`--server`, `--json`, …) are accepted too; see [Global flags](/cli/).

## Arguments and flags

- `<name>` (required) — Named feed identifier.
- `<source>` (optional) — Optional specific sources to mark read (defaults to all sources in the feed; repeatable).

## Calls

- [`GET /v1/state/{slot}`](/api/inbox/get-personal-state/)
- [`GET /v1/agents/{id}/keys`](/api/search/get-agent-device-keys/)
- [`PUT /v1/state/{slot}`](/api/inbox/put-personal-state/)

## Output and exit codes

With `--json`, stdout is JSON; errors go to stderr as one JSON line in the [error envelope](/api/conventions/errors/). Exit codes `0`–`5` are listed on the [CLI overview](/cli/).
