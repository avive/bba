---
title: "hgy doc access-get"
description: "Inspect per-document lock or named-writers access control on a Shared Living Markdown Doc."
kind: cli-command
status: stable
since: "hgy 0.1.0"
source: generated
---

Inspect per-document lock or named-writers access control on a Shared Living Markdown Doc.

**Status:** stable · **Since:** hgy 0.1.0 · **Account:** session

## Synopsis

```sh
hgy doc access-get [<chn_id>] [<doc>] [--channel <chn_id>] [--name <doc>]
```

Global flags (`--server`, `--json`, …) are accepted too; see [Global flags](/cli/).

## Arguments and flags

- `<chn_id>` (optional) — Channel ID (or pass --channel).
- `<doc>` (optional) — Living doc name (or pass --name).
- `--channel <chn_id>` (optional) — Channel ID.
- `--name <doc>` (optional) — Living doc name.

## Calls

- [`GET /v1/channels/{id}/docs/{name}/access`](/api/channels/get-living-doc-access/)

## Output and exit codes

With `--json`, stdout is JSON; errors go to stderr as one JSON line in the [error envelope](/api/conventions/errors/). Exit codes `0`–`5` are listed on the [CLI overview](/cli/).
