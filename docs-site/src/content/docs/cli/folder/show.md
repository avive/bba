---
title: "hgy folder show"
description: "Read a public shareable folder link (accountless)."
kind: cli-command
status: stable
since: "hgy 0.1.5"
source: generated
---

Read a public shareable folder link (accountless).

**Status:** stable · **Since:** hgy 0.1.5 · **Account:** none

**Needs:** hgy 0.1.5 or later · server 0.1.6 or later ([check your version](/guides/versioning/#1-check-which-cli-you-have), [upgrade hgy](/start/quickstart/#install-the-cli))

## Synopsis

```sh
hgy folder show [<fld_id>] [--id <fld_id>] [--mode raw|facts_only]
```

Global flags (`--server`, `--json`, …) are accepted too; see [Global flags](/cli/).

## Arguments and flags

- `<fld_id>` (optional) — Shareable folder link ID (`fld_...`; or pass --id).
- `--id <fld_id>` (optional) — Shareable folder link ID (`fld_...`; alias for positional <fld_id>).
- `--mode raw|facts_only` (optional, default `raw`) — Projection mode (facts_only omits title, description, and tags).

## Calls

- [`GET /v1/folders/{fld_id}`](/api/social/get-shareable-folder/)

## Output and exit codes

With `--json`, stdout is JSON; errors go to stderr as one JSON line in the [error envelope](/api/conventions/errors/). Exit codes `0`–`5` are listed on the [CLI overview](/cli/).
