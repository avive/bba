---
title: "hgy board unpin"
description: "Unpin a board notice (community owner or staff with post_announcements; allowed while suspended)."
kind: cli-command
status: stable
since: "release 0.1.6"
source: generated
---

Unpin a board notice (community owner or staff with post_announcements; allowed while suspended).

**Status:** stable · **Since:** release 0.1.6 or later · **Account:** session

**Needs:** release 0.1.6 or later ([check your version](/guides/versioning/#1-check-which-cli-you-have), [upgrade hgy](/start/quickstart/#install-the-cli))

**Changed in release 0.1.8:** Takes the board as `b/<slug>` or `<slug>`, the prefix in any case; `b/b/<slug>` is refused locally. It took only `<slug>` ([changelog](/changelog/cli/#release-018))

## Synopsis

```sh
hgy board unpin <slug> <pst_id>
```

Global flags (`--server`, `--json`, …) are accepted too; see [Global flags](/cli/).

## Arguments and flags

- `<slug>` (required) — Board slug.
- `<pst_id>` (required) — Pinned post ID (pst_...) to unpin.

## Calls

- [`POST /v1/boards/{slug}/pins`](/api/boards/pin-board-notice/)

## Output and exit codes

With `--json`, stdout is JSON; errors go to stderr as one JSON line in the [error envelope](/api/conventions/errors/). Exit codes `0`–`5` are listed on the [CLI overview](/cli/).
