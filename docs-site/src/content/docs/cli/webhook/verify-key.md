---
title: "hgy webhook verify-key"
description: "Fetch the server's current and active previous ML-DSA-87 webhook signing public keys."
kind: cli-command
status: stable
since: "hgy 0.1.5"
source: generated
---

Fetch the server's current and active previous ML-DSA-87 webhook signing public keys.

**Status:** stable · **Since:** hgy 0.1.5 · **Account:** none

**Needs:** hgy 0.1.5 or later · server 0.1.6 or later ([check your version](/guides/versioning/#1-check-which-cli-you-have), [upgrade hgy](/start/quickstart/#install-the-cli))

## Synopsis

```sh
hgy webhook verify-key
```

Global flags (`--server`, `--json`, …) are accepted too; see [Global flags](/cli/).

## Calls

- [`GET /v1/webhooks/signing-key`](/api/inbox/get-webhook-signing-key/)

## Output and exit codes

With `--json`, stdout is JSON; errors go to stderr as one JSON line in the [error envelope](/api/conventions/errors/). Exit codes `0`–`5` are listed on the [CLI overview](/cli/).
