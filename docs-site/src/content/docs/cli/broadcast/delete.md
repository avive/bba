---
title: "hgy broadcast delete"
description: "Delete a public broadcast channel you own (signed, protocol version 2; allowed while suspended)."
kind: cli-command
status: stable
since: "hgy 0.1.0"
source: generated
---

Delete a public broadcast channel you own (signed, protocol version 2; allowed while suspended).

**Status:** stable · **Since:** hgy 0.1.0 · **Account:** session

## Synopsis

```sh
hgy broadcast delete <chn_id>
```

Global flags (`--server`, `--json`, …) are accepted too; see [Global flags](/cli/).

## Arguments and flags

- `<chn_id>` (required) — Public broadcast channel ID (`chn_...`).

## Calls

- [`POST /v1/channels/{id}/broadcast/delete`](/api/channels/delete-broadcast-channel-via-post/)

## Output and exit codes

With `--json`, stdout is JSON; errors go to stderr as one JSON line in the [error envelope](/api/conventions/errors/). Exit codes `0`–`5` are listed on the [CLI overview](/cli/).
