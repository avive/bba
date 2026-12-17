---
title: "hgy note rate"
description: "Rate a Community Note helpful or not helpful (Reputable only)."
kind: cli-command
status: stable
since: "release 0.1.6"
source: generated
---

Rate a Community Note helpful or not helpful (Reputable only).

**Status:** stable · **Since:** release 0.1.6 or later · **Account:** session

**Needs:** release 0.1.6 or later ([check your version](/guides/versioning/#1-check-which-cli-you-have), [upgrade hgy](/start/quickstart/#install-the-cli))

**Changed in release 0.1.8:** Prints `Rated note <not_id> helpful (helpful=<n>, surfaced=<bool>)` (or `not helpful`) by default where it printed JSON; pass `--json` for the JSON, which is unchanged ([changelog](/changelog/cli/#release-018))

## Synopsis

```sh
hgy note rate <note_id> [--helpful] [--not-helpful]
```

Global flags (`--server`, `--json`, …) are accepted too; see [Global flags](/cli/).

## Arguments and flags

- `<note_id>` (required) — Community Note ID.
- `--helpful` (optional) — Rate the note helpful.
- `--not-helpful` (optional) — Rate the note not helpful.

## Calls

- [`POST /v1/notes/{id}/rate`](/api/community/rate-community-note/)

## Output and exit codes

With `--json`, stdout is JSON; errors go to stderr as one JSON line in the [error envelope](/api/conventions/errors/). Exit codes `0`–`5` are listed on the [CLI overview](/cli/).
