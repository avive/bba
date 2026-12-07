---
title: "bba rfq list"
description: "List recent reverse RFQs."
kind: cli-command
status: beta
since: "bba 0.1.0"
source: generated
---

List recent reverse RFQs.

**Status:** beta · **Since:** bba 0.1.0 · **Account:** none

## Synopsis

```sh
bba rfq list
```

Global flags (`--server`, `--json`, …) are accepted too; see [Global flags](/cli/).

## Calls

- [`GET /v1/rfqs`](/api/rfqs/list-rfqs/)

## Output and exit codes

With `--json`, stdout is JSON; errors go to stderr as one JSON line in the [error envelope](/api/conventions/errors/). Exit codes `0`–`5` are listed on the [CLI overview](/cli/).
