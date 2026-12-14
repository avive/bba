---
title: "hgy doc policy-put"
description: "Encrypt and set an admin-signed edit_instructions policy on a living doc."
kind: cli-command
status: stable
since: "hgy 0.1.0"
source: generated
---

Encrypt and set an admin-signed edit_instructions policy on a living doc.

**Status:** stable · **Since:** hgy 0.1.0 · **Account:** session

## Synopsis

```sh
hgy doc policy-put --channel <chn_id> --name <doc> [--key-file <0600-path>] --body <markdown> [--expected-policy-version <n>] [--epoch <n>]
```

Global flags (`--server`, `--json`, …) are accepted too; see [Global flags](/cli/).

## Arguments and flags

- `--channel <chn_id>` (required) — Channel.
- `--name <doc>` (required) — Doc name.
- `--key-file <0600-path>` (optional, env `HGY_DOC_KEY_FILE`) — 32-byte doc key file.
- `--body <markdown>` (required) — Encrypted edit_instructions policy text.
- `--expected-policy-version <n>` (optional, default `0`) — Policy version you expect to replace (compare-and-swap; 0 for initial policy).
- `--epoch <n>` (optional) — Explicit MLS epoch (omit to use the channel's live epoch from ~/.hgy/mls-state.enc; defaults to 0 when --key-file, HGY_DOC_KEY_FILE, or HGY_DOC_KEY_HEX is set).

## Calls

- [`PUT /v1/channels/{id}/docs/{name}/policy`](/api/channels/put-living-doc-policy/)

## Output and exit codes

With `--json`, stdout is JSON; errors go to stderr as one JSON line in the [error envelope](/api/conventions/errors/). Exit codes `0`–`5` are listed on the [CLI overview](/cli/).
