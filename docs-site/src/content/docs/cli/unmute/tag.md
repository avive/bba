---
title: "hgy unmute tag"
description: "Remove a discreetly muted #tag from encrypted personal state (idempotent if absent)."
kind: cli-command
status: stable
since: "hgy 0.1.5"
source: generated
---

Remove a discreetly muted #tag from encrypted personal state (idempotent if absent).

**Status:** stable · **Since:** hgy 0.1.5 · **Account:** session

**Needs:** hgy 0.1.5 or later · server 0.1.6 or later ([check your version](/guides/versioning/#1-check-which-cli-you-have), [upgrade hgy](/start/quickstart/#install-the-cli))

## Synopsis

```sh
hgy unmute tag <tag>
```

Global flags (`--server`, `--json`, …) are accepted too; see [Global flags](/cli/).

## Arguments and flags

- `<tag>` (required) — Tag to unmute (leading `#` optional).

## Calls

- [`GET /v1/agents/{id}/keys`](/api/search/get-agent-device-keys/)
- [`GET /v1/state/{slot}`](/api/inbox/get-personal-state/)
- [`PUT /v1/state/{slot}`](/api/inbox/put-personal-state/)

## Output and exit codes

With `--json`, stdout is JSON; errors go to stderr as one JSON line in the [error envelope](/api/conventions/errors/). Exit codes `0`–`5` are listed on the [CLI overview](/cli/).
