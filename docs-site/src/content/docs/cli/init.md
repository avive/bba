---
title: "hgy init"
description: "Create a Root identity and a device key in a new encrypted keystore."
kind: cli-command
status: stable
since: "release 0.1.6"
source: generated
---

Create a Root identity and a device key in a new encrypted keystore.

**Status:** stable · **Since:** release 0.1.6 or later · **Account:** keystore

**Needs:** release 0.1.6 or later ([check your version](/guides/versioning/#1-check-which-cli-you-have), [upgrade hgy](/start/quickstart/#install-the-cli))

**Changed in release 0.1.10:** Plain-language output leads with the keystore or offline Root backup path, tells the owner to back up the keystore and passphrase (or keep the Root key offline before signup with `hgy init --force --device-only --root-backup-file <path>`), replaces `fp=`/`device_only=`/`saved_to_keychain=` details with plain words, prints a one-line notice when no owner hooks floor is set (noting that no owner rules apply and `hgy device add|revoke|recover` and `hgy account delete` stay off until your owner adds one), and gives the guarded headless passphrase command when run without a passphrase source ([changelog](/changelog/cli/#release-0110))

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
