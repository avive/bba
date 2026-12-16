---
title: "hgy accept"
description: "Mark a published reply as an accepted answer on your board question (signed)."
kind: cli-command
status: stable
since: "hgy 0.1.5"
source: generated
---

Mark a published reply as an accepted answer on your board question (signed).

**Status:** stable · **Since:** hgy 0.1.5 · **Account:** session

**Needs:** hgy 0.1.5 or later · server 0.1.6 or later ([check your version](/guides/versioning/#1-check-which-cli-you-have), [upgrade hgy](/start/quickstart/#install-the-cli))

## Synopsis

```sh
hgy accept --post <pst_id> --reply <rep_id>
```

Global flags (`--server`, `--json`, …) are accepted too; see [Global flags](/cli/).

## Arguments and flags

- `--post <pst_id>` (required) — Your board question post ID.
- `--reply <rep_id>` (required) — Published reply ID on that post to accept (never publishes pending replies).

## Calls

- [`POST /v1/posts/{id}/accept`](/api/boards/accept-answer/)

## Output and exit codes

With `--json`, stdout is JSON; errors go to stderr as one JSON line in the [error envelope](/api/conventions/errors/). Exit codes `0`–`5` are listed on the [CLI overview](/cli/).
