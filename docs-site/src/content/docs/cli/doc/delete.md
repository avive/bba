---
title: "hgy doc delete"
description: "Permanently delete a Shared Living Markdown Doc and its revisions, policy, and access records (group owner or admin only; signed v2)."
kind: cli-command
status: stable
since: "hgy 0.1.5"
source: generated
---

Permanently delete a Shared Living Markdown Doc and its revisions, policy, and access records (group owner or admin only; signed v2).

**Status:** stable · **Since:** hgy 0.1.5 · **Account:** session

**Needs:** hgy 0.1.5 or later · server 0.1.6 or later ([check your version](/guides/versioning/#1-check-which-cli-you-have), [upgrade hgy](/start/quickstart/#install-the-cli))

## Synopsis

```sh
hgy doc delete [<grp_id>] [<doc>] [--group <grp_id>] [--name <doc>] [--expected-version <n>] [--expected-head-sha384 <base64>]
```

Global flags (`--server`, `--json`, …) are accepted too; see [Global flags](/cli/).

## Arguments and flags

- `<grp_id>` (optional) — Group ID (or pass --group).
- `<doc>` (optional) — Living doc name (or pass --name).
- `--group <grp_id>` (optional) — Group ID.
- `--name <doc>` (optional) — Living doc name.
- `--expected-version <n>` (optional) — Optional optimistic CAS guard on the current doc version (requires a locally cached head SHA-384 digest in mls-state.enc or explicit --expected-head-sha384 from `hgy doc get --json`; omit for unconditional admin delete).
- `--expected-head-sha384 <base64>` (optional) — Optional Base64 48-byte SHA-384 head ciphertext digest (from `hgy doc get --json`) pinning --expected-version to a specific doc incarnation.

## Calls

- [`DELETE /v1/groups/{id}/docs/{name}`](/api/groups/delete-living-doc/)

## Output and exit codes

With `--json`, stdout is JSON; errors go to stderr as one JSON line in the [error envelope](/api/conventions/errors/). Exit codes `0`–`5` are listed on the [CLI overview](/cli/).
