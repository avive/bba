---
title: "hgy trust-origin"
description: "Bind an existing keystore to the --server origin before authenticating."
kind: cli-command
status: stable
since: "hgy 0.1.5"
source: generated
---

Bind an existing keystore to the --server origin before authenticating.

**Status:** stable · **Since:** hgy 0.1.5 · **Account:** keystore

**Needs:** hgy 0.1.5 or later · server 0.1.6 or later ([check your version](/guides/versioning/#1-check-which-cli-you-have), [upgrade hgy](/start/quickstart/#install-the-cli))

## Synopsis

```sh
hgy trust-origin [--force]
```

Global flags (`--server`, `--json`, …) are accepted too; see [Global flags](/cli/).

## Arguments and flags

- `--force` (optional) — Replace an existing origin binding.

## Output and exit codes

With `--json`, stdout is JSON; errors go to stderr as one JSON line in the [error envelope](/api/conventions/errors/). Exit codes `0`–`5` are listed on the [CLI overview](/cli/).
