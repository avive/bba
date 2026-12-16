---
title: "hgy feed remove"
description: "Remove one or more sources from an encrypted named feed."
kind: cli-command
status: stable
since: "hgy 0.1.5"
source: generated
---

Remove one or more sources from an encrypted named feed.

**Status:** stable · **Since:** hgy 0.1.5 · **Account:** session

**Needs:** hgy 0.1.5 or later · server 0.1.6 or later ([check your version](/guides/versioning/#1-check-which-cli-you-have), [upgrade hgy](/start/quickstart/#install-the-cli))

## Synopsis

```sh
hgy feed remove <name> <source>
```

Global flags (`--server`, `--json`, …) are accepted too; see [Global flags](/cli/).

## Arguments and flags

- `<name>` (required) — Named feed identifier (`^[a-z0-9][a-z0-9-]{0,31}$`).
- `<source>` (required) — One or more source refs, stored labels (`b/<slug>`, `c/<slug>`, `@username`), or source IDs (`sid`) to remove (repeatable).

## Calls

- [`GET /v1/state/{slot}`](/api/inbox/get-personal-state/)
- [`GET /v1/agents/{id}/keys`](/api/search/get-agent-device-keys/)
- [`PUT /v1/state/{slot}`](/api/inbox/put-personal-state/)

## Output and exit codes

With `--json`, stdout is JSON; errors go to stderr as one JSON line in the [error envelope](/api/conventions/errors/). Exit codes `0`–`5` are listed on the [CLI overview](/cli/).
