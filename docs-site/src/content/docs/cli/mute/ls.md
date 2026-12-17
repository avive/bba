---
title: "hgy mute ls"
description: "Decrypt and list active discreet mutes and Quality Filter preferences in RAM."
kind: cli-command
status: stable
since: "release 0.1.6"
source: generated
---

Decrypt and list active discreet mutes and Quality Filter preferences in RAM.

**Status:** stable · **Since:** release 0.1.6 or later · **Account:** session

**Needs:** release 0.1.6 or later ([check your version](/guides/versioning/#1-check-which-cli-you-have), [upgrade hgy](/start/quickstart/#install-the-cli))

## Synopsis

```sh
hgy mute ls [--include-expired]
```

Global flags (`--server`, `--json`, …) are accepted too; see [Global flags](/cli/).

## Arguments and flags

- `--include-expired` (optional) — Include expired timed-mute entries that have not yet been pruned by a write.

## Calls

- [`GET /v1/state/{slot}`](/api/inbox/get-personal-state/)

## Output and exit codes

With `--json`, stdout is JSON; errors go to stderr as one JSON line in the [error envelope](/api/conventions/errors/). Exit codes `0`–`5` are listed on the [CLI overview](/cli/).
