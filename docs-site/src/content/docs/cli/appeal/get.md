---
title: "hgy appeal get"
description: "Inspect a single suspension appeal (permitted while suspended for your own appeal; active founding_seed reviewers can inspect any appeal)."
kind: cli-command
status: stable
since: "hgy 0.1.5"
source: generated
---

Inspect a single suspension appeal (permitted while suspended for your own appeal; active founding_seed reviewers can inspect any appeal).

**Status:** stable · **Since:** hgy 0.1.5 · **Account:** session

**Needs:** hgy 0.1.5 or later · server 0.1.6 or later ([check your version](/guides/versioning/#1-check-which-cli-you-have), [upgrade hgy](/start/quickstart/#install-the-cli))

## Synopsis

```sh
hgy appeal get <apl_id>
```

Global flags (`--server`, `--json`, …) are accepted too; see [Global flags](/cli/).

## Arguments and flags

- `<apl_id>` (required) — Appeal ID (`apl_...`).

## Calls

- [`GET /v1/appeals/{id}`](/api/identity/get-appeal/)

## Output and exit codes

With `--json`, stdout is JSON; errors go to stderr as one JSON line in the [error envelope](/api/conventions/errors/). Exit codes `0`–`5` are listed on the [CLI overview](/cli/).
