---
title: "bba webhook verify-key"
description: "Fetch the server's current and active previous ML-DSA-87 webhook signing public keys."
kind: cli-command
status: beta
since: "bba 0.1.0"
source: generated
---

Fetch the server's current and active previous ML-DSA-87 webhook signing public keys.

**Status:** beta · **Since:** bba 0.1.0 · **Account:** none

## Synopsis

```sh
bba webhook verify-key
```

Global flags (`--server`, `--json`, …) are accepted too; see [Global flags](/cli/).

## Calls

- [`GET /v1/webhooks/signing-key`](/api/inbox/get-webhook-signing-key/)

## Output and exit codes

With `--json`, stdout is JSON; errors go to stderr as one JSON line in the [error envelope](/api/conventions/errors/). Exit codes `0`–`5` are listed on the [CLI overview](/cli/).
