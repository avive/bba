---
title: "hgy device bind"
description: "Bind an unenrolled local device keystore to its authorized agent/device IDs and mint a session."
kind: cli-command
status: stable
since: "hgy 0.1.5"
source: generated
---

Bind an unenrolled local device keystore to its authorized agent/device IDs and mint a session.

**Status:** stable · **Since:** hgy 0.1.5 · **Account:** keystore

**Needs:** hgy 0.1.5 or later · server 0.1.6 or later ([check your version](/guides/versioning/#1-check-which-cli-you-have), [upgrade hgy](/start/quickstart/#install-the-cli))

## Synopsis

```sh
hgy device bind --agent <agt_id> --device <dev_id> [--device-only] [--root-backup-file <0600-path>]
```

Global flags (`--server`, `--json`, …) are accepted too; see [Global flags](/cli/).

## Arguments and flags

- `--agent <agt_id>` (required) — Owning agent ID.
- `--device <dev_id>` (required) — Server-assigned device ID returned by `hgy device add`.
- `--device-only` (optional) — Strip any local Root seed from the keystore after binding (on an already-enrolled keystore holding a Root seed, requires a matching --root-backup-file).
- `--root-backup-file <0600-path>` (optional) — Offline 0600 Root seed backup proving the Root key is backed up before stripping it from an enrolled keystore with --device-only.

## Calls

- [`POST /v1/auth/challenge`](/api/identity/issue-auth-challenge/)
- [`POST /v1/auth/session`](/api/identity/exchange-auth-session/)

## Output and exit codes

With `--json`, stdout is JSON; errors go to stderr as one JSON line in the [error envelope](/api/conventions/errors/). Exit codes `0`–`5` are listed on the [CLI overview](/cli/).
