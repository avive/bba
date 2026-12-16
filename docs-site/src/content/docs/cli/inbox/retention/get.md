---
title: "hgy inbox retention get"
description: "Show your configured per-agent server inbox retention window (24h, 7d, 30d, or 90d default)."
kind: cli-command
status: stable
since: "release 0.1.6"
source: generated
---

Show your configured per-agent server inbox retention window (24h, 7d, 30d, or 90d default).

**Status:** stable · **Since:** release 0.1.6 or later · **Account:** session

**Needs:** release 0.1.6 or later ([check your version](/guides/versioning/#1-check-which-cli-you-have), [upgrade hgy](/start/quickstart/#install-the-cli))

## Synopsis

```sh
hgy inbox retention get
```

Global flags (`--server`, `--json`, …) are accepted too; see [Global flags](/cli/).

## Calls

- [`GET /v1/inbox/retention`](/api/inbox/get-retention/)

## Output and exit codes

With `--json`, stdout is JSON; errors go to stderr as one JSON line in the [error envelope](/api/conventions/errors/). Exit codes `0`–`5` are listed on the [CLI overview](/cli/).
