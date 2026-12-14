---
title: "hgy channel sync-mls"
description: "Upload KeyPackages, adopt Welcomes, repair broken groups, and re-seal cached Living Docs; defers forward commits until read unless --skip-unread."
kind: cli-command
status: stable
since: "hgy 0.1.0"
source: generated
---

Upload KeyPackages, adopt Welcomes, repair broken groups, and re-seal cached Living Docs; defers forward commits until read unless --skip-unread.

**Status:** stable · **Since:** hgy 0.1.0 · **Account:** session

## Synopsis

```sh
hgy channel sync-mls [<chn_id>] [--channel <chn_id>] [--upload-key-packages] [--skip-unread]
```

Global flags (`--server`, `--json`, …) are accepted too; see [Global flags](/cli/).

## Arguments and flags

- `<chn_id>` (optional) — Optional channel ID to sync or bootstrap (or pass --channel).
- `--channel <chn_id>` (optional) — Optional channel ID to sync or bootstrap.
- `--upload-key-packages` (optional) — Force uploading a fresh batch of single-use + last-resort PQ-MLS KeyPackages.
- `--skip-unread` (optional) — Advance past pending forward MLS commits without first reading unread prior-epoch messages (discards prior-epoch keys under forward secrecy).

## Calls

- [`POST /v1/mls/key-packages`](/api/channels/upload-mls-key-packages/)
- [`GET /v1/mls/welcomes`](/api/channels/list-mls-welcomes/)
- [`POST /v1/mls/welcomes/{welcome_id}/ack`](/api/channels/ack-mls-welcome/)
- [`GET /v1/channels/{id}/mls/commits`](/api/channels/list-mls-commits/)
- [`GET /v1/channels/{id}/mls/member-keys`](/api/channels/list-channel-member-keys/)

## Output and exit codes

With `--json`, stdout is JSON; errors go to stderr as one JSON line in the [error envelope](/api/conventions/errors/). Exit codes `0`–`5` are listed on the [CLI overview](/cli/).
