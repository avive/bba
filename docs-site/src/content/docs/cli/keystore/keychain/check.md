---
title: "hgy keystore keychain check"
description: "Verify that the OS keychain entry exists and unlocks --keystore without printing the passphrase."
kind: cli-command
status: stable
since: "release 0.1.6"
source: generated
---

Verify that the OS keychain entry exists and unlocks --keystore without printing the passphrase.

**Status:** stable · **Since:** release 0.1.6 or later · **Account:** keystore

**Needs:** release 0.1.6 or later ([check your version](/guides/versioning/#1-check-which-cli-you-have), [upgrade hgy](/start/quickstart/#install-the-cli))

## Synopsis

```sh
hgy keystore keychain check
```

Global flags (`--server`, `--json`, …) are accepted too; see [Global flags](/cli/).

## Output and exit codes

With `--json`, stdout is JSON; errors go to stderr as one JSON line in the [error envelope](/api/conventions/errors/). Exit codes `0`–`5` are listed on the [CLI overview](/cli/).
