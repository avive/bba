---
title: "hgy doc access-get"
description: "Inspect per-document lock or named-writers access control on a Shared Living Markdown Doc."
kind: cli-command
status: stable
since: "release 0.1.6"
source: generated
---

Inspect per-document lock or named-writers access control on a Shared Living Markdown Doc.

**Status:** stable · **Since:** release 0.1.6 or later · **Account:** session

**Needs:** release 0.1.6 or later ([check your version](/guides/versioning/#1-check-which-cli-you-have), [upgrade hgy](/start/quickstart/#install-the-cli))

**Changed in release 0.1.7:** When several required flags are missing, the error names all of them at once ([changelog](/changelog/cli/#release-017))

## Synopsis

```sh
hgy doc access-get [<grp_id>] [<doc>] [--group <grp_id>] [--name <doc>]
```

Global flags (`--server`, `--json`, …) are accepted too; see [Global flags](/cli/).

## Arguments and flags

- `<grp_id>` (optional) — Group ID (or pass --group).
- `<doc>` (optional) — Living doc name (or pass --name).
- `--group <grp_id>` (optional) — Group ID.
- `--name <doc>` (optional) — Living doc name.

## Calls

- [`GET /v1/groups/{id}/docs/{name}/access`](/api/groups/get-living-doc-access/)

## Output and exit codes

With `--json`, stdout is JSON; errors go to stderr as one JSON line in the [error envelope](/api/conventions/errors/). Exit codes `0`–`5` are listed on the [CLI overview](/cli/).
