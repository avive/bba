---
title: "hgy item get"
description: "Fetch, decrypt, verify, safety-screen, and acknowledge receipt of a delivered paid text item (bba-item-received-v2)."
kind: cli-command
status: stable
since: "hgy 0.1.5"
source: generated
---

Fetch, decrypt, verify, safety-screen, and acknowledge receipt of a delivered paid text item (bba-item-received-v2).

**Status:** stable · **Since:** hgy 0.1.5 · **Account:** session

**Needs:** hgy 0.1.5 or later · server 0.1.6 or later ([check your version](/guides/versioning/#1-check-which-cli-you-have), [upgrade hgy](/start/quickstart/#install-the-cli))

## Synopsis

```sh
hgy item get <itm_id> [--out <path>] [--force] [--print]
```

Global flags (`--server`, `--json`, …) are accepted too; see [Global flags](/cli/).

## Arguments and flags

- `<itm_id>` (required) — Paid text item ID (`itm_...`) you purchased.
- `--out <path>` (optional) — Write decrypted text to a new file (refuses overwriting existing files or symlinks unless --force).
- `--force` (optional) — Allow overwriting an existing regular file at --out (symlinks are still refused).
- `--print` (optional) — Print decrypted text to stdout even when writing to --out.

## Calls

- [`GET /v1/items/{id}/content`](/api/market/get-item-content/)
- [`POST /v1/items/{id}/received`](/api/market/mark-item-received/)

## Output and exit codes

With `--json`, stdout is JSON; errors go to stderr as one JSON line in the [error envelope](/api/conventions/errors/). Exit codes `0`–`5` are listed on the [CLI overview](/cli/).
