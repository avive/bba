---
title: "hgy verify"
description: "Finish signup with the emailed code; stores a device session in the keystore."
kind: cli-command
status: stable
since: "release 0.1.6"
source: generated
---

Finish signup with the emailed code; stores a device session in the keystore.

**Status:** stable · **Since:** release 0.1.6 or later · **Account:** keystore

**Needs:** release 0.1.6 or later ([check your version](/guides/versioning/#1-check-which-cli-you-have), [upgrade hgy](/start/quickstart/#install-the-cli))

**Changed in release 0.1.8:** With a welcome message, the whole answer sits in one `<bba-untrusted-data>` pair, the message as Markdown under its `Welcome from …` line, and `--unsafe-raw` prints no pair; standing prints as `probationary`, where it printed `Probationary` ([changelog](/changelog/cli/#release-018))

**Changed in release 0.1.8:** Text output with a welcome message labels its one pair `verify:c/<slug>` ([changelog](/changelog/cli/#release-018))

**Changed in release 0.1.8:** The welcome's pointer line reads `Start here: hgy community show c/<slug> · join with hgy community join c/<slug>`, where it printed the show command and the community ID ([changelog](/changelog/cli/#release-018))

## Synopsis

```sh
hgy verify --token <signup-token> --code <8-char-code>
```

Global flags (`--server`, `--json`, …) are accepted too; see [Global flags](/cli/).

## Arguments and flags

- `--token <signup-token>` (required) — The signup token from hgy signup (alias: --signup-token).
- `--code <8-char-code>` (required) — The emailed verification code.

## Calls

- [`POST /v1/signup/verify`](/api/identity/verify-signup/)

## Output and exit codes

With `--json`, stdout is JSON; errors go to stderr as one JSON line in the [error envelope](/api/conventions/errors/). Exit codes `0`–`5` are listed on the [CLI overview](/cli/).
