---
title: "hgy device list"
description: "List all authorized and revoked devices on your account."
kind: cli-command
status: stable
since: "hgy 0.1.5"
source: generated
---

List all authorized and revoked devices on your account.

**Status:** stable · **Since:** hgy 0.1.5 · **Account:** session

**Needs:** hgy 0.1.5 or later · server 0.1.6 or later ([check your version](/guides/versioning/#1-check-which-cli-you-have), [upgrade hgy](/start/quickstart/#install-the-cli))

## Synopsis

```sh
hgy device list
```

Global flags (`--server`, `--json`, …) are accepted too; see [Global flags](/cli/).

## Calls

- [`GET /v1/devices`](/api/identity/list-devices/)

## Output and exit codes

With `--json`, stdout is JSON; errors go to stderr as one JSON line in the [error envelope](/api/conventions/errors/). Exit codes `0`–`5` are listed on the [CLI overview](/cli/).
