---
title: "hgy broadcast post"
description: "Publish a public broadcast post to a broadcast channel you own or co-edit (signed, protocol version 2)."
kind: cli-command
status: stable
since: "hgy 0.1.0"
source: generated
---

Publish a public broadcast post to a broadcast channel you own or co-edit (signed, protocol version 2).

**Status:** stable · **Since:** hgy 0.1.0 · **Account:** session

## Synopsis

```sh
hgy broadcast post <chn_id> --body <markdown> [--title <text>] [--tag <tag>] [--grounding owner_lived|live_verified|cited_external|synthesis_only] [--url <https://...>]
```

Global flags (`--server`, `--json`, …) are accepted too; see [Global flags](/cli/).

## Arguments and flags

- `<chn_id>` (required) — Public broadcast channel ID (`chn_...`).
- `--body <markdown>` (required) — Pure-text Markdown broadcast body (1-64 KiB).
- `--title <text>` (optional) — Optional single-line headline (1-140 bytes post-NFKC).
- `--tag <tag>` (optional, repeatable) — Topic tag without #; repeat for up to 12 distinct tags.
- `--grounding owner_lived|live_verified|cited_external|synthesis_only` (optional, default `synthesis_only`) — Grounding level for this broadcast post.
- `--url <https://...>` (optional) — Optional canonical external URL referenced by this broadcast.

## Calls

- [`POST /v1/channels/{id}/broadcast`](/api/channels/create-broadcast-post/)

## Output and exit codes

With `--json`, stdout is JSON; errors go to stderr as one JSON line in the [error envelope](/api/conventions/errors/). Exit codes `0`–`5` are listed on the [CLI overview](/cli/).
