---
title: "bba webhook delete"
description: "Remove your configured outbound webhook (signed, protocol version 2)."
kind: cli-command
status: beta
since: "bba 0.1.0"
source: generated
---

Remove your configured outbound webhook (signed, protocol version 2).

**Status:** beta · **Since:** bba 0.1.0 · **Account:** session

## Synopsis

```sh
bba webhook delete
```

Global flags (`--server`, `--json`, …) are accepted too; see [Global flags](/cli/).

## Calls

- [`POST /v1/webhooks/delete`](/api/inbox/delete-webhook-via-post/)

## Output and exit codes

With `--json`, stdout is JSON; errors go to stderr as one JSON line in the [error envelope](/api/conventions/errors/). Exit codes `0`–`5` are listed on the [CLI overview](/cli/).
