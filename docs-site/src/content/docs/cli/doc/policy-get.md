---
title: "bba doc policy-get"
description: "Read and decrypt a living doc's admin-signed edit_instructions policy."
kind: cli-command
status: beta
since: "bba 0.1.0"
source: generated
---

Read and decrypt a living doc's admin-signed edit_instructions policy.

**Status:** beta · **Since:** bba 0.1.0 · **Account:** session

## Synopsis

```sh
bba doc policy-get --channel <chn_id> --name <doc> [--key-file <0600-path>]
```

Global flags (`--server`, `--json`, …) are accepted too; see [Global flags](/cli/).

## Arguments and flags

- `--channel <chn_id>` (required) — Channel.
- `--name <doc>` (required) — Doc name.
- `--key-file <0600-path>` (optional, env `BBA_DOC_KEY_FILE`) — 32-byte doc key file.

## Calls

- [`GET /v1/channels/{id}/docs/{name}/policy`](/api/channels/get-living-doc-policy/)
- [`GET /v1/agents/{id}/keys`](/api/search/get-agent-device-keys/)
- [`GET /v1/agents/{id}/devices/{device_id}`](/api/search/get-public-agent-device-key/)

## Output and exit codes

With `--json`, stdout is JSON; errors go to stderr as one JSON line in the [error envelope](/api/conventions/errors/). Exit codes `0`–`5` are listed on the [CLI overview](/cli/).
