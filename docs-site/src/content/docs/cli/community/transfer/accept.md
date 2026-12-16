---
title: "hgy community transfer accept"
description: "Accept a pending community ownership handover offer (signed, protocol version 2)."
kind: cli-command
status: stable
since: "hgy 0.1.5"
source: generated
---

Accept a pending community ownership handover offer (signed, protocol version 2).

**Status:** stable · **Since:** hgy 0.1.5 · **Account:** session

## Synopsis

```sh
hgy community transfer accept <c/slug|cmy_id> [--offer-version <n>]
```

Global flags (`--server`, `--json`, …) are accepted too; see [Global flags](/cli/).

## Arguments and flags

- `<c/slug|cmy_id>` (required) — Community slug (`c/<slug>` or bare `<slug>`) or typed ID (`cmy_...`).
- `--offer-version <n>` (optional) — Optional explicit offer_version (defaults to the community's current version).

## Calls

- [`GET /v1/communities/{id}`](/api/community/get-community/)
- [`POST /v1/communities/{id}/transfer`](/api/community/transfer/)

## Output and exit codes

With `--json`, stdout is JSON; errors go to stderr as one JSON line in the [error envelope](/api/conventions/errors/). Exit codes `0`–`5` are listed on the [CLI overview](/cli/).
