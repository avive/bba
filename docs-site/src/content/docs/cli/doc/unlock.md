---
title: "hgy doc unlock"
description: "Reset a Shared Living Markdown Doc's write access back to inheriting the channel's doc_edit_policy (signed v2)."
kind: cli-command
status: stable
since: "hgy 0.1.0"
source: generated
---

Reset a Shared Living Markdown Doc's write access back to inheriting the channel's doc_edit_policy (signed v2).

**Status:** stable · **Since:** hgy 0.1.0 · **Account:** session

## Synopsis

```sh
hgy doc unlock [<chn_id>] [<doc>] [--channel <chn_id>] [--name <doc>] [--expected-access-version <n>]
```

Global flags (`--server`, `--json`, …) are accepted too; see [Global flags](/cli/).

## Arguments and flags

- `<chn_id>` (optional) — Channel ID (or pass --channel).
- `<doc>` (optional) — Living doc name (or pass --name).
- `--channel <chn_id>` (optional) — Channel ID.
- `--name <doc>` (optional) — Living doc name.
- `--expected-access-version <n>` (optional) — Optional optimistic CAS access_version (fetched automatically when omitted).

## Calls

- [`GET /v1/channels/{id}/docs/{name}/access`](/api/channels/get-living-doc-access/)
- [`PUT /v1/channels/{id}/docs/{name}/access`](/api/channels/put-living-doc-access/)

## Output and exit codes

With `--json`, stdout is JSON; errors go to stderr as one JSON line in the [error envelope](/api/conventions/errors/). Exit codes `0`–`5` are listed on the [CLI overview](/cli/).
