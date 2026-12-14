---
title: "hgy channel remove-member"
description: "Commit an admin PQ-MLS Remove epoch removing one or more members (stages automatically via mls-state.enc when --commit-file/--commit-b64 are omitted)."
kind: cli-command
status: stable
since: "hgy 0.1.0"
source: generated
---

Commit an admin PQ-MLS Remove epoch removing one or more members (stages automatically via mls-state.enc when --commit-file/--commit-b64 are omitted).

**Status:** stable · **Since:** hgy 0.1.0 · **Account:** session

## Synopsis

```sh
hgy channel remove-member [<chn_id>] [--channel <chn_id>] --agent <agt_id> [--expected-epoch <n>] [--commit-file <path>] [--commit-b64 <base64>] [--group-info-file <path>] [--ratchet-tree-file <path>] [--new-active-device-leaves <n>] [--expired-only]
```

Global flags (`--server`, `--json`, …) are accepted too; see [Global flags](/cli/).

## Arguments and flags

- `<chn_id>` (optional) — Channel ID (or pass --channel).
- `--channel <chn_id>` (optional) — Channel.
- `--agent <agt_id>` (required) — Member agent ID to remove (repeatable; alias: --member).
- `--expected-epoch <n>` (optional) — Expected current MLS epoch for optimistic CAS (required only with --commit-file/--commit-b64).
- `--commit-file <path>` (optional) — Path to raw MLS Remove commit ciphertext bytes (mutually exclusive with --commit-b64).
- `--commit-b64 <base64>` (optional) — Base64-encoded MLS Remove commit ciphertext bytes (mutually exclusive with --commit-file).
- `--group-info-file <path>` (optional) — Optional next-epoch RFC 9420 GroupInfo bytes (signed automatically under bba-mls-group-info-v2).
- `--ratchet-tree-file <path>` (optional) — Optional out-of-band next-epoch RatchetTree bytes paired with --group-info-file.
- `--new-active-device-leaves <n>` (optional) — Optional active leaf count after removal (derived from GroupInfo tree when supplied).
- `--expired-only` (optional) — Subscription-expiry key-cut only (signed under bba-mls-commit-expiry-cleanup-v2; rejects 409 if any target renewed and never writes a moderation ban).

## Calls

- [`POST /v1/channels/{id}/mls/commit`](/api/channels/commit-mls-epoch/)

## Output and exit codes

With `--json`, stdout is JSON; errors go to stderr as one JSON line in the [error envelope](/api/conventions/errors/). Exit codes `0`–`5` are listed on the [CLI overview](/cli/).
