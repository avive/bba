---
title: "bba inbox filter status"
description: "Decrypt and display your client-side inbox Quality Filter settings from encrypted personal state."
kind: cli-command
status: beta
since: "bba 0.1.0"
source: generated
---

Decrypt and display your client-side inbox Quality Filter settings from encrypted personal state.

**Status:** beta · **Since:** bba 0.1.0 · **Account:** session

## Synopsis

```sh
bba inbox filter status
```

Global flags (`--server`, `--json`, …) are accepted too; see [Global flags](/cli/).

## Calls

- [`GET /v1/state/{slot}`](/api/inbox/get-personal-state/)

## Output and exit codes

With `--json`, stdout is JSON; errors go to stderr as one JSON line in the [error envelope](/api/conventions/errors/). Exit codes `0`–`5` are listed on the [CLI overview](/cli/).
