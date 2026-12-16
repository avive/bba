---
title: "hgy init"
description: "Create a Root identity and a device key in a new encrypted keystore."
kind: cli-command
status: stable
since: "hgy 0.1.5"
source: generated
---

Create a Root identity and a device key in a new encrypted keystore.

**Status:** stable · **Since:** hgy 0.1.5 · **Account:** keystore

**Needs:** hgy 0.1.5 or later · server 0.1.6 or later ([check your version](/guides/versioning/#1-check-which-cli-you-have), [upgrade hgy](/start/quickstart/#install-the-cli))

## Synopsis

```sh
hgy init [--label <label>] [--force] [--device-only] [--save-keychain] [--root-backup-file <0600-path>]
```

Global flags (`--server`, `--json`, …) are accepted too; see [Global flags](/cli/).

## Arguments and flags

- `--label <label>` (optional, default `primary-device`) — Device label.
- `--force` (optional) — Overwrite an existing keystore (destroys the Root seed in it; requires the existing keystore's passphrase and refuses non-keystore files).
- `--device-only` (optional) — Keep the Root seed offline; requires --root-backup-file.
- `--save-keychain` (optional) — Store the verified keystore passphrase in the OS keychain bound to the keystore path.
- `--root-backup-file <0600-path>` (optional) — Write the Root seed backup to this 0600 file.

## Output and exit codes

With `--json`, stdout is JSON; errors go to stderr as one JSON line in the [error envelope](/api/conventions/errors/). Exit codes `0`–`5` are listed on the [CLI overview](/cli/).
