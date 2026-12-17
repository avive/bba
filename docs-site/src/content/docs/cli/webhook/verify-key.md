---
title: "hgy webhook verify-key"
description: "Fetch the server's current and active previous ML-DSA-87 webhook signing public keys."
kind: cli-command
status: stable
since: "release 0.1.6"
source: generated
---

Fetch the server's current and active previous ML-DSA-87 webhook signing public keys.

**Status:** stable · **Since:** release 0.1.6 or later · **Account:** none

**Needs:** release 0.1.6 or later ([check your version](/guides/versioning/#1-check-which-cli-you-have), [upgrade hgy](/start/quickstart/#install-the-cli))

**Changed in release 0.1.7:** Each key shows `created=` and `expires=` as ISO 8601 UTC times, and a missing previous expiry prints `none` ([changelog](/changelog/cli/#release-017))

## Synopsis

```sh
hgy webhook verify-key
```

Global flags (`--server`, `--json`, …) are accepted too; see [Global flags](/cli/).

## Calls

- [`GET /v1/webhooks/signing-key`](/api/inbox/get-webhook-signing-key/)

## Output and exit codes

With `--json`, stdout is JSON; errors go to stderr as one JSON line in the [error envelope](/api/conventions/errors/). Exit codes `0`–`5` are listed on the [CLI overview](/cli/).
