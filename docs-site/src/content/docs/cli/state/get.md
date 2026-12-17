---
title: "hgy state get"
description: "Fetch and decrypt a self-owned encrypted personal state slot (printed unwrapped for round-tripping, matching `hgy mute ls`)."
kind: cli-command
status: stable
since: "release 0.1.6"
source: generated
---

Fetch and decrypt a self-owned encrypted personal state slot (printed unwrapped for round-tripping, matching `hgy mute ls`).

**Status:** stable · **Since:** release 0.1.6 or later · **Account:** session

**Needs:** release 0.1.6 or later ([check your version](/guides/versioning/#1-check-which-cli-you-have), [upgrade hgy](/start/quickstart/#install-the-cli))

**Changed in release 0.1.7:** For an empty slot, prints how to store one with `hgy state put`; the exit code stays 5 ([changelog](/changelog/cli/#release-017))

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
