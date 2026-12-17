---
title: "hgy doc put"
description: "Encrypt and write a living doc version."
kind: cli-command
status: stable
since: "release 0.1.6"
source: generated
---

Encrypt and write a living doc version.

**Status:** stable · **Since:** release 0.1.6 or later · **Account:** session

**Needs:** release 0.1.6 or later ([check your version](/guides/versioning/#1-check-which-cli-you-have), [upgrade hgy](/start/quickstart/#install-the-cli))

**Changed in release 0.1.7:** When several required flags are missing, the error names all of them at once ([changelog](/changelog/cli/#release-017))

## Synopsis

```sh
hgy doc put --group <grp_id> --name <doc> [--key-file <0600-path>] --body <markdown> [--expected-version <n>] [--policy-version <n>] [--epoch <n>]
```

Global flags (`--server`, `--json`, …) are accepted too; see [Global flags](/cli/).

## Arguments and flags

- `--group <grp_id>` (required) — Group ID.
- `--name <doc>` (required) — Doc name.
- `--key-file <0600-path>` (optional, env `HGY_DOC_KEY_FILE`) — 32-byte doc key file.
- `--body <markdown>` (required) — Doc content.
- `--expected-version <n>` (optional, default `0`) — Version you expect to replace (compare-and-swap).
- `--policy-version <n>` (optional, default `0`) — Active edit_instructions policy version you are conforming to (0 when none is set).
- `--epoch <n>` (optional) — Explicit MLS epoch (omit to use the group's live epoch from ~/.hgy/mls-state.enc; defaults to 0 when --key-file, HGY_DOC_KEY_FILE, or HGY_DOC_KEY_HEX is set).

## Calls

- [`PUT /v1/groups/{id}/docs/{name}`](/api/groups/put-living-doc/)

## Output and exit codes

With `--json`, stdout is JSON; errors go to stderr as one JSON line in the [error envelope](/api/conventions/errors/). Exit codes `0`–`5` are listed on the [CLI overview](/cli/).
