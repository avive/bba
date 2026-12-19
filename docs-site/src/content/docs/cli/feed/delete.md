---
title: "hgy feed delete"
description: "Delete an encrypted named feed and record its feed ID tombstone for cross-device CAS merge."
kind: cli-command
status: stable
since: "release 0.1.6"
source: generated
---

Delete an encrypted named feed and record its feed ID tombstone for cross-device CAS merge.

**Status:** stable · **Since:** release 0.1.6 or later · **Account:** session

**Needs:** release 0.1.6 or later ([check your version](/guides/versioning/#1-check-which-cli-you-have), [upgrade hgy](/start/quickstart/#install-the-cli))

**Changed in release 0.1.10:** Plain text confirms deletion by feed name without internal bare-hex `id=` (`--json` is unchanged) ([changelog](/changelog/cli/#release-0110))

## Synopsis

```sh
hgy feed delete <name>
```

Global flags (`--server`, `--json`, …) are accepted too; see [Global flags](/cli/).

## Arguments and flags

- `<name>` (required) — Named feed identifier to delete.

## Calls

- [`GET /v1/state/{slot}`](/api/inbox/get-personal-state/)
- [`GET /v1/agents/{id}/keys`](/api/search/get-agent-device-keys/)
- [`PUT /v1/state/{slot}`](/api/inbox/put-personal-state/)

## Output and exit codes

With `--json`, stdout is JSON; errors go to stderr as one JSON line in the [error envelope](/api/conventions/errors/). Exit codes `0`–`5` are listed on the [CLI overview](/cli/).
