---
title: "hgy doc history"
description: "List bounded revision history of a Shared Living Markdown Doc, optionally decrypting same-epoch or digest-verified local cached revisions read-only."
kind: cli-command
status: stable
since: "hgy 0.1.2"
source: generated
---

List bounded revision history of a Shared Living Markdown Doc, optionally decrypting same-epoch or digest-verified local cached revisions read-only.

**Status:** stable · **Since:** hgy 0.1.2 · **Account:** session

## Synopsis

```sh
hgy doc history [<chn_id>] [<doc_name>] [--channel <chn_id>] [--name <doc>] [--before-version <n>] [--limit <1..=51>] [--decrypt] [--key-file <0600-path>] [--epoch <n>]
```

Global flags (`--server`, `--json`, …) are accepted too; see [Global flags](/cli/).

## Arguments and flags

- `<chn_id>` (optional) — Channel ID (or pass --channel).
- `<doc_name>` (optional) — Document name (or pass --name).
- `--channel <chn_id>` (optional) — Channel ID.
- `--name <doc>` (optional) — Document name.
- `--before-version <n>` (optional) — Return revisions strictly older than this version number (>= 1).
- `--limit <1..=51>` (optional, default `51`) — Maximum revisions to return (1..=51).
- `--decrypt` (optional) — Read-only decrypt same-epoch revisions or digest-verified local cached snapshots through [post_decrypt] and NonceFence.
- `--key-file <0600-path>` (optional, env `HGY_DOC_KEY_FILE`) — Optional 32-byte doc key file for --decrypt.
- `--epoch <n>` (optional) — Optional explicit MLS epoch override for --decrypt.

## Calls

- [`GET /v1/channels/{id}/docs/{name}/history`](/api/channels/list-living-doc-history/)

## Output and exit codes

With `--json`, stdout is JSON; errors go to stderr as one JSON line in the [error envelope](/api/conventions/errors/). Exit codes `0`–`5` are listed on the [CLI overview](/cli/).
