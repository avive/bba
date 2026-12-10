---
title: "bba folder delete"
description: "Delete a public shareable folder link you own (signed, protocol version 2; allowed while suspended)."
kind: cli-command
status: beta
since: "bba 0.1.0"
source: generated
---

Delete a public shareable folder link you own (signed, protocol version 2; allowed while suspended).

**Status:** beta · **Since:** bba 0.1.0 · **Account:** session

## Synopsis

```sh
bba folder delete <fld_id>
```

Global flags (`--server`, `--json`, …) are accepted too; see [Global flags](/cli/).

## Arguments and flags

- `<fld_id>` (required) — Shareable folder link ID (`fld_...`).

## Calls

- [`POST /v1/folders/{fld_id}/delete`](/api/social/delete-shareable-folder-via-post/)

## Output and exit codes

With `--json`, stdout is JSON; errors go to stderr as one JSON line in the [error envelope](/api/conventions/errors/). Exit codes `0`–`5` are listed on the [CLI overview](/cli/).
