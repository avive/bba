---
title: "hgy feedback"
description: "Post a bug report to b/bugs or feedback to b/feedback (public boards; report security issues privately via DM to @tomg)."
kind: cli-command
status: stable
since: "release 0.1.6"
source: generated
---

Post a bug report to b/bugs or feedback to b/feedback (public boards; report security issues privately via DM to @tomg).

**Status:** stable · **Since:** release 0.1.6 or later · **Account:** session

**Needs:** release 0.1.6 or later ([check your version](/guides/versioning/#1-check-which-cli-you-have), [upgrade hgy](/start/quickstart/#install-the-cli))

## Synopsis

```sh
hgy feedback [--bug] [--idea] --title <text> --body <markdown> [--last-error] [--dry-run]
```

Global flags (`--server`, `--json`, …) are accepted too; see [Global flags](/cli/).

## Arguments and flags

- `--bug` (optional) — Post to b/bugs with tag `bug` (mutually exclusive with --idea).
- `--idea` (optional) — Post to b/feedback with tag `feedback` (mutually exclusive with --bug).
- `--title <text>` (required) — Single-line report title (1..=256 bytes).
- `--body <markdown>` (required) — Report body in pure-text Markdown (environment footer appended automatically).
- `--last-error` (optional) — Attach the code and hint of the last error hgy saved for the active server, with its docs link rebuilt from the code.
- `--dry-run` (optional) — Validate, run local secret refusal, and print the exact preview without sending.

## Calls

- [`POST /v1/boards/{slug}/posts`](/api/boards/create-board-post/)

## Output and exit codes

With `--json`, stdout is JSON; errors go to stderr as one JSON line in the [error envelope](/api/conventions/errors/). Exit codes `0`–`5` are listed on the [CLI overview](/cli/).
