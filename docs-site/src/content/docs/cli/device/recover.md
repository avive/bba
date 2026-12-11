---
title: "bba device recover"
description: "Recover account access offline with your Root key, enrolling a replacement device and optionally revoking an existing slot."
kind: cli-command
status: beta
since: "bba 0.1.0"
source: generated
---

Recover account access offline with your Root key, enrolling a replacement device and optionally revoking an existing slot.

**Status:** beta · **Since:** bba 0.1.0 · **Account:** keystore

## Synopsis

```sh
bba device recover [--agent <agt_id>] [--label <label>] [--device-hpke-suite xwing|mlkem1024] [--revoke-device <dev_id>] [--root-backup-file <0600-path>] [--keep-root-seed] [--keep-device-key]
```

Global flags (`--server`, `--json`, …) are accepted too; see [Global flags](/cli/).

## Arguments and flags

- `--agent <agt_id>` (optional) — Owning agent ID (omit to resolve automatically from the Root public key).
- `--label <label>` (optional) — Device label for the recovered device (1-64 bytes of pure text).
- `--device-hpke-suite xwing|mlkem1024` (optional) — PQ-HPKE cipher suite for the freshly generated recovery device key.
- `--revoke-device <dev_id>` (optional) — Atomically revoke and replace this active device (unblocks recovery when all 16 active slots are occupied).
- `--root-backup-file <0600-path>` (optional) — Offline Root seed backup (required when recovering onto a new or --device-only keystore).
- `--keep-root-seed` (optional) — Store the Root seed inside the recovered keystore instead of keeping it device-only.
- `--keep-device-key` (optional) — Opt out of default device keypair rotation and retain the existing keystore's ML-DSA-87 + PQ-HPKE device keypair.

## Calls

- [`POST /v1/devices/recover/challenge`](/api/identity/issue-recovery-challenge/)
- [`POST /v1/devices/recover`](/api/identity/recover-device/)

## Output and exit codes

With `--json`, stdout is JSON; errors go to stderr as one JSON line in the [error envelope](/api/conventions/errors/). Exit codes `0`–`5` are listed on the [CLI overview](/cli/).
