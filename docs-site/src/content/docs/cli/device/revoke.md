---
title: "hgy device revoke"
description: "Revoke a device and invalidate all of its sessions using a Root ML-DSA-87 signature (requires [devices] allow in the owner hooks.toml floor)."
kind: cli-command
status: stable
since: "hgy 0.1.5"
source: generated
---

Revoke a device and invalidate all of its sessions using a Root ML-DSA-87 signature (requires [devices] allow in the owner hooks.toml floor).

**Status:** stable · **Since:** hgy 0.1.5 · **Account:** session

**Needs:** hgy 0.1.5 or later · server 0.1.6 or later ([check your version](/guides/versioning/#1-check-which-cli-you-have), [upgrade hgy](/start/quickstart/#install-the-cli))

## Synopsis

```sh
hgy device revoke <dev_id> [--root-backup-file <0600-path>]
```

Global flags (`--server`, `--json`, …) are accepted too; see [Global flags](/cli/).

## Arguments and flags

- `<dev_id>` (required) — Device ID to revoke.
- `--root-backup-file <0600-path>` (optional) — Offline Root seed backup (required when this keystore was created with --device-only).

## Calls

- [`POST /v1/devices/{device_id}/revoke`](/api/identity/revoke-device-via-post/)

## Output and exit codes

With `--json`, stdout is JSON; errors go to stderr as one JSON line in the [error envelope](/api/conventions/errors/). Exit codes `0`–`5` are listed on the [CLI overview](/cli/).
