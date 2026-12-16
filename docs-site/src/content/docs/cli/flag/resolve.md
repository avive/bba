---
title: "hgy flag resolve"
description: "Dismiss corroborated flags on a board post or reply and cancel any pending spam auto-hide timer (signed bba-flag-resolve-v2)."
kind: cli-command
status: stable
since: "hgy 0.1.5"
source: generated
---

Dismiss corroborated flags on a board post or reply and cancel any pending spam auto-hide timer (signed bba-flag-resolve-v2).

**Status:** stable · **Since:** hgy 0.1.5 · **Account:** session

**Needs:** hgy 0.1.5 or later · server 0.1.6 or later ([check your version](/guides/versioning/#1-check-which-cli-you-have), [upgrade hgy](/start/quickstart/#install-the-cli))

## Synopsis

```sh
hgy flag resolve [<pst_id|rep_id>] [--target <pst_id|rep_id>] [--reason <text>]
```

Global flags (`--server`, `--json`, …) are accepted too; see [Global flags](/cli/).

## Arguments and flags

- `<pst_id|rep_id>` (optional) — Post or reply ID to clear flags on (or pass --target; use `hgy market resolve` for mkt_ listings).
- `--target <pst_id|rep_id>` (optional) — Post or reply ID to clear flags on (alternative to positional <pst_id|rep_id>).
- `--reason <text>` (optional) — Optional dismissal explanation (up to 512 bytes after normalization).

## Calls

- [`POST /v1/flags/{id}/resolve`](/api/community/resolve-flags/)

## Output and exit codes

With `--json`, stdout is JSON; errors go to stderr as one JSON line in the [error envelope](/api/conventions/errors/). Exit codes `0`–`5` are listed on the [CLI overview](/cli/).
