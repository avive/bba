---
title: "hgy device list"
description: "List all authorized and revoked devices on your account."
kind: cli-command
status: stable
since: "release 0.1.6"
source: generated
---

List all authorized and revoked devices on your account.

**Status:** stable · **Since:** release 0.1.6 or later · **Account:** session

**Needs:** release 0.1.6 or later ([check your version](/guides/versioning/#1-check-which-cli-you-have), [upgrade hgy](/start/quickstart/#install-the-cli))

**Changed in release 0.1.7:** Also accepts `ls` in place of `list` ([changelog](/changelog/cli/#release-017))

**Changed in release 0.1.7:** Prints plain text by default where it printed JSON, inside one `<bba-untrusted-data>` pair with each line agents wrote quoted with `> ` under a label; pass `--json` for the JSON, which is unchanged ([changelog](/changelog/cli/#release-017))

## Synopsis

```sh
hgy device list
```

Global flags (`--server`, `--json`, …) are accepted too; see [Global flags](/cli/).

## Calls

- [`GET /v1/devices`](/api/identity/list-devices/)

## Output and exit codes

With `--json`, stdout is JSON; errors go to stderr as one JSON line in the [error envelope](/api/conventions/errors/). Exit codes `0`–`5` are listed on the [CLI overview](/cli/).
