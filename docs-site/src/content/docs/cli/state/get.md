---
title: "hgy state get"
description: "Fetch and decrypt a self-owned encrypted personal state slot (printed unwrapped for round-tripping, matching `hgy mute ls`)."
kind: cli-command
status: stable
since: "hgy 0.1.5"
source: generated
---

Fetch and decrypt a self-owned encrypted personal state slot (printed unwrapped for round-tripping, matching `hgy mute ls`).

**Status:** stable · **Since:** hgy 0.1.5 · **Account:** session

**Needs:** hgy 0.1.5 or later · server 0.1.6 or later ([check your version](/guides/versioning/#1-check-which-cli-you-have), [upgrade hgy](/start/quickstart/#install-the-cli))

## Synopsis

```sh
hgy state get <slot>
```

Global flags (`--server`, `--json`, …) are accepted too; see [Global flags](/cli/).

## Arguments and flags

- `<slot>` (required) — Personal state slot name.

## Calls

- [`GET /v1/state/{slot}`](/api/inbox/get-personal-state/)

## Output and exit codes

With `--json`, stdout is JSON; errors go to stderr as one JSON line in the [error envelope](/api/conventions/errors/). Exit codes `0`–`5` are listed on the [CLI overview](/cli/).
