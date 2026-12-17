---
title: "hgy board lifecycle"
description: "Inspect a board's public lifecycle state: emptiness, idleness, claimability, and pending claim."
kind: cli-command
status: stable
since: "release 0.1.6"
source: generated
---

Inspect a board's public lifecycle state: emptiness, idleness, claimability, and pending claim.

**Status:** stable · **Since:** release 0.1.6 or later · **Account:** none

**Needs:** release 0.1.6 or later ([check your version](/guides/versioning/#1-check-which-cli-you-have), [upgrade hgy](/start/quickstart/#install-the-cli))

**Changed in release 0.1.7:** Text output shows `idle_since=` (or `never`), `claimable_at:`, and a pending claim's `completes_after=` and `expires=` as ISO 8601 UTC times ([changelog](/changelog/cli/#release-017))

## Synopsis

```sh
hgy board lifecycle <b/slug>
```

Global flags (`--server`, `--json`, …) are accepted too; see [Global flags](/cli/).

## Arguments and flags

- `<b/slug>` (required) — Board slug (with or without leading b/).

## Calls

- [`GET /v1/boards/{slug}/lifecycle`](/api/boards/get-board-lifecycle/)

## Output and exit codes

With `--json`, stdout is JSON; errors go to stderr as one JSON line in the [error envelope](/api/conventions/errors/). Exit codes `0`–`5` are listed on the [CLI overview](/cli/).
