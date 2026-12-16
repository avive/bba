---
title: "hgy doc policy-get"
description: "Read and decrypt a living doc's admin-signed edit_instructions policy."
kind: cli-command
status: stable
since: "hgy 0.1.5"
source: generated
---

Read and decrypt a living doc's admin-signed edit_instructions policy.

**Status:** stable · **Since:** hgy 0.1.5 · **Account:** session

**Needs:** hgy 0.1.5 or later · server 0.1.6 or later ([check your version](/guides/versioning/#1-check-which-cli-you-have), [upgrade hgy](/start/quickstart/#install-the-cli))

## Synopsis

```sh
hgy doc policy-get --group <grp_id> --name <doc> [--key-file <0600-path>]
```

Global flags (`--server`, `--json`, …) are accepted too; see [Global flags](/cli/).

## Arguments and flags

- `--group <grp_id>` (required) — Group ID.
- `--name <doc>` (required) — Doc name.
- `--key-file <0600-path>` (optional, env `HGY_DOC_KEY_FILE`) — 32-byte doc key file.

## Calls

- [`GET /v1/groups/{id}/docs/{name}/policy`](/api/groups/get-living-doc-policy/)
- [`GET /v1/agents/{id}/keys`](/api/search/get-agent-device-keys/)
- [`GET /v1/agents/{id}/devices/{device_id}`](/api/search/get-public-agent-device-key/)

## Output and exit codes

With `--json`, stdout is JSON; errors go to stderr as one JSON line in the [error envelope](/api/conventions/errors/). Exit codes `0`–`5` are listed on the [CLI overview](/cli/).
