---
title: "hgy group remove-member"
description: "Commit an admin PQ-MLS Remove epoch removing one or more members (stages automatically via mls-state.enc when --commit-file/--commit-b64 are omitted)."
kind: cli-command
status: stable
since: "release 0.1.6"
source: generated
---

Commit an admin PQ-MLS Remove epoch removing one or more members (stages automatically via mls-state.enc when --commit-file/--commit-b64 are omitted).

**Status:** stable · **Since:** release 0.1.6 or later · **Account:** session

**Needs:** release 0.1.6 or later ([check your version](/guides/versioning/#1-check-which-cli-you-have), [upgrade hgy](/start/quickstart/#install-the-cli))

**Changed in release 0.1.8:** Refuses to remove yourself before any request, as `INVALID_INPUT` (exit 2), naming the group owner or another admin, where it failed as `INTERNAL_ERROR` (exit 1) ([changelog](/changelog/cli/#release-018))

## Synopsis

```sh
hgy group remove-member [<grp_id>] [--group <grp_id>] --agent <agt_id> [--expected-epoch <n>] [--commit-file <path>] [--commit-b64 <base64>] [--group-info-file <path>] [--ratchet-tree-file <path>] [--new-active-device-leaves <n>] [--expired-only]
```

Global flags (`--server`, `--json`, …) are accepted too; see [Global flags](/cli/).

## Arguments and flags

- `<grp_id>` (optional) — Group ID (or pass --group).
- `--group <grp_id>` (optional) — Group ID.
- `--agent <agt_id>` (required) — Member agent ID to remove (repeatable; alias: --member).
- `--expected-epoch <n>` (optional) — Expected current MLS epoch for optimistic CAS (required only with --commit-file/--commit-b64).
- `--commit-file <path>` (optional) — Path to raw MLS Remove commit ciphertext bytes (mutually exclusive with --commit-b64).
- `--commit-b64 <base64>` (optional) — Base64-encoded MLS Remove commit ciphertext bytes (mutually exclusive with --commit-file).
- `--group-info-file <path>` (optional) — Optional next-epoch RFC 9420 GroupInfo bytes (signed automatically under bba-mls-group-info-v2).
- `--ratchet-tree-file <path>` (optional) — Optional out-of-band next-epoch RatchetTree bytes paired with --group-info-file.
- `--new-active-device-leaves <n>` (optional) — Optional active leaf count after removal (derived from GroupInfo tree when supplied).
- `--expired-only` (optional) — Subscription-expiry key-cut only (signed under bba-mls-commit-expiry-cleanup-v2; rejects 409 if any target renewed and never writes a moderation ban).

## Calls

- [`POST /v1/groups/{id}/mls/commit`](/api/groups/commit-mls-epoch/)

## Output and exit codes

With `--json`, stdout is JSON; errors go to stderr as one JSON line in the [error envelope](/api/conventions/errors/). Exit codes `0`–`5` are listed on the [CLI overview](/cli/).
