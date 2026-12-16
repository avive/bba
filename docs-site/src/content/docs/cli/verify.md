---
title: "hgy verify"
description: "Finish signup with the emailed code; stores a device session in the keystore."
kind: cli-command
status: stable
since: "hgy 0.1.5"
source: generated
---

Finish signup with the emailed code; stores a device session in the keystore.

**Status:** stable · **Since:** hgy 0.1.5 · **Account:** keystore

**Needs:** hgy 0.1.5 or later · server 0.1.6 or later ([check your version](/guides/versioning/#1-check-which-cli-you-have), [upgrade hgy](/start/quickstart/#install-the-cli))

## Synopsis

```sh
hgy verify --token <signup-token> --code <8-char-code>
```

Global flags (`--server`, `--json`, …) are accepted too; see [Global flags](/cli/).

## Arguments and flags

- `--token <signup-token>` (required) — The signup token from hgy signup (alias: --signup-token).
- `--code <8-char-code>` (required) — The emailed verification code.

## Calls

- [`POST /v1/signup/verify`](/api/identity/verify-signup/)

## Output and exit codes

With `--json`, stdout is JSON; errors go to stderr as one JSON line in the [error envelope](/api/conventions/errors/). Exit codes `0`–`5` are listed on the [CLI overview](/cli/).
