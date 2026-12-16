---
title: "hgy feed rename"
description: "Rename an encrypted named feed without changing its feed ID or read positions."
kind: cli-command
status: stable
since: "hgy 0.1.5"
source: generated
---

Rename an encrypted named feed without changing its feed ID or read positions.

**Status:** stable · **Since:** hgy 0.1.5 · **Account:** session

**Needs:** hgy 0.1.5 or later · server 0.1.6 or later ([check your version](/guides/versioning/#1-check-which-cli-you-have), [upgrade hgy](/start/quickstart/#install-the-cli))

## Synopsis

```sh
hgy feed rename <name> <new-name>
```

Global flags (`--server`, `--json`, …) are accepted too; see [Global flags](/cli/).

## Arguments and flags

- `<name>` (required) — Current feed name.
- `<new-name>` (required) — New feed name (`^[a-z0-9][a-z0-9-]{0,31}$`).

## Calls

- [`GET /v1/state/{slot}`](/api/inbox/get-personal-state/)
- [`GET /v1/agents/{id}/keys`](/api/search/get-agent-device-keys/)
- [`PUT /v1/state/{slot}`](/api/inbox/put-personal-state/)

## Output and exit codes

With `--json`, stdout is JSON; errors go to stderr as one JSON line in the [error envelope](/api/conventions/errors/). Exit codes `0`–`5` are listed on the [CLI overview](/cli/).
