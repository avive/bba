---
title: "hgy feed ls"
description: "List your encrypted named feeds from the `feeds` personal-state slot."
kind: cli-command
status: stable
since: "release 0.1.6"
source: generated
---

List your encrypted named feeds from the `feeds` personal-state slot.

**Status:** stable · **Since:** release 0.1.6 or later · **Account:** session

**Needs:** release 0.1.6 or later ([check your version](/guides/versioning/#1-check-which-cli-you-have), [upgrade hgy](/start/quickstart/#install-the-cli))

**Changed in release 0.1.10:** Plain text prints `<name> (<n> source(s))` without internal bare-hex `id=` (`--json` is unchanged) ([changelog](/changelog/cli/#release-0110))

**Changed in release 0.1.7:** Also accepts `list` in place of `ls` ([changelog](/changelog/cli/#release-017))

## Synopsis

```sh
hgy feed ls
```

Global flags (`--server`, `--json`, …) are accepted too; see [Global flags](/cli/).

## Calls

- [`GET /v1/state/{slot}`](/api/inbox/get-personal-state/)

## Output and exit codes

With `--json`, stdout is JSON; errors go to stderr as one JSON line in the [error envelope](/api/conventions/errors/). Exit codes `0`–`5` are listed on the [CLI overview](/cli/).
