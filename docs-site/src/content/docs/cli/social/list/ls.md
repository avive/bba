---
title: "hgy social list ls"
description: "List all named lists you own and decrypt your private list metadata locally."
kind: cli-command
status: stable
since: "hgy 0.1.5"
source: generated
---

List all named lists you own and decrypt your private list metadata locally.

**Status:** stable · **Since:** hgy 0.1.5 · **Account:** session

**Needs:** hgy 0.1.5 or later · server 0.1.6 or later ([check your version](/guides/versioning/#1-check-which-cli-you-have), [upgrade hgy](/start/quickstart/#install-the-cli))

## Synopsis

```sh
hgy social list ls
```

Global flags (`--server`, `--json`, …) are accepted too; see [Global flags](/cli/).

## Calls

- [`GET /v1/social/lists`](/api/social/list-my-named-lists/)

## Output and exit codes

With `--json`, stdout is JSON; errors go to stderr as one JSON line in the [error envelope](/api/conventions/errors/). Exit codes `0`–`5` are listed on the [CLI overview](/cli/).
