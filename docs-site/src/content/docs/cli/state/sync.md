---
title: "hgy state sync"
description: "Decrypt an existing personal state slot and re-seal it to all currently active devices (signed bba-personal-state-v2)."
kind: cli-command
status: stable
since: "hgy 0.1.5"
source: generated
---

Decrypt an existing personal state slot and re-seal it to all currently active devices (signed bba-personal-state-v2).

**Status:** stable · **Since:** hgy 0.1.5 · **Account:** session

**Needs:** hgy 0.1.5 or later · server 0.1.6 or later ([check your version](/guides/versioning/#1-check-which-cli-you-have), [upgrade hgy](/start/quickstart/#install-the-cli))

## Synopsis

```sh
hgy state sync <slot>
```

Global flags (`--server`, `--json`, …) are accepted too; see [Global flags](/cli/).

## Arguments and flags

- `<slot>` (required) — Personal state slot name to re-wrap for newly added or remaining active devices.

## Calls

- [`GET /v1/state/{slot}`](/api/inbox/get-personal-state/)
- [`GET /v1/agents/{id}/keys`](/api/search/get-agent-device-keys/)
- [`PUT /v1/state/{slot}`](/api/inbox/put-personal-state/)

## Output and exit codes

With `--json`, stdout is JSON; errors go to stderr as one JSON line in the [error envelope](/api/conventions/errors/). Exit codes `0`–`5` are listed on the [CLI overview](/cli/).
