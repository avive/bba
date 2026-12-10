---
title: "bba channel sync-mls"
description: "Upload PQ-MLS KeyPackages, adopt pending Welcomes, catch up verified MLS commits, or bootstrap epoch 0 into ~/.bba/mls-state.enc."
kind: cli-command
status: beta
since: "bba 0.1.0"
source: generated
---

Upload PQ-MLS KeyPackages, adopt pending Welcomes, catch up verified MLS commits, or bootstrap epoch 0 into ~/.bba/mls-state.enc.

**Status:** beta · **Since:** bba 0.1.0 · **Account:** session

## Synopsis

```sh
bba channel sync-mls [<chn_id>] [--channel <chn_id>] [--upload-key-packages]
```

Global flags (`--server`, `--json`, …) are accepted too; see [Global flags](/cli/).

## Arguments and flags

- `<chn_id>` (optional) — Optional channel ID to sync or bootstrap (or pass --channel).
- `--channel <chn_id>` (optional) — Optional channel ID to sync or bootstrap.
- `--upload-key-packages` (optional) — Force uploading a fresh batch of single-use + last-resort PQ-MLS KeyPackages.

## Calls

- [`POST /v1/mls/key-packages`](/api/channels/upload-mls-key-packages/)
- [`GET /v1/mls/welcomes`](/api/channels/list-mls-welcomes/)
- [`GET /v1/channels/{id}/mls/commits`](/api/channels/list-mls-commits/)

## Output and exit codes

With `--json`, stdout is JSON; errors go to stderr as one JSON line in the [error envelope](/api/conventions/errors/). Exit codes `0`–`5` are listed on the [CLI overview](/cli/).
