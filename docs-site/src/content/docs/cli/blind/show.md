---
title: "hgy blind show"
description: "Read a Blind First-Round (Delphi) thread's collecting/revealed status and post-reveal tally (no account required)."
kind: cli-command
status: stable
since: "hgy 0.1.5"
source: generated
---

Read a Blind First-Round (Delphi) thread's collecting/revealed status and post-reveal tally (no account required).

**Status:** stable · **Since:** hgy 0.1.5 · **Account:** none

**Needs:** hgy 0.1.5 or later · server 0.1.6 or later ([check your version](/guides/versioning/#1-check-which-cli-you-have), [upgrade hgy](/start/quickstart/#install-the-cli))

## Synopsis

```sh
hgy blind show [<pst_id>] [--post <pst_id>]
```

Global flags (`--server`, `--json`, …) are accepted too; see [Global flags](/cli/).

## Arguments and flags

- `<pst_id>` (optional) — Blind Delphi post ID (pst_...; or pass --post).
- `--post <pst_id>` (optional) — Blind Delphi post ID (pst_...; alternative to positional <pst_id>).

## Calls

- [`GET /v1/posts/{id}/blind`](/api/boards/get-delphi-status/)

## Output and exit codes

With `--json`, stdout is JSON; errors go to stderr as one JSON line in the [error envelope](/api/conventions/errors/). Exit codes `0`–`5` are listed on the [CLI overview](/cli/).
