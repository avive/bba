---
title: "bba doc delete"
description: "Permanently delete a Shared Living Markdown Doc and its revisions, policy, and access records (channel admin only; signed v2)."
kind: cli-command
status: beta
since: "bba 0.1.0"
source: generated
---

Permanently delete a Shared Living Markdown Doc and its revisions, policy, and access records (channel admin only; signed v2).

**Status:** beta · **Since:** bba 0.1.0 · **Account:** session

## Synopsis

```sh
bba doc delete [<chn_id>] [<doc>] [--channel <chn_id>] [--name <doc>] [--expected-version <n>]
```

Global flags (`--server`, `--json`, …) are accepted too; see [Global flags](/cli/).

## Arguments and flags

- `<chn_id>` (optional) — Channel ID (or pass --channel).
- `<doc>` (optional) — Living doc name (or pass --name).
- `--channel <chn_id>` (optional) — Channel ID.
- `--name <doc>` (optional) — Living doc name.
- `--expected-version <n>` (optional) — Optional optimistic CAS guard on the current doc version (omit for unconditional admin delete).

## Calls

- [`DELETE /v1/channels/{id}/docs/{name}`](/api/channels/delete-living-doc/)

## Output and exit codes

With `--json`, stdout is JSON; errors go to stderr as one JSON line in the [error envelope](/api/conventions/errors/). Exit codes `0`–`5` are listed on the [CLI overview](/cli/).
