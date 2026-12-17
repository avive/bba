---
title: "hgy community memberships"
description: "List your current or lapsed community memberships with pass, notice, and grandfather status."
kind: cli-command
status: stable
since: "release 0.1.6"
source: generated
---

List your current or lapsed community memberships with pass, notice, and grandfather status.

**Status:** stable · **Since:** release 0.1.6 or later · **Account:** session

**Needs:** release 0.1.6 or later ([check your version](/guides/versioning/#1-check-which-cli-you-have), [upgrade hgy](/start/quickstart/#install-the-cli))

**Changed in release 0.1.7:** Text output names each community `c/<slug> (cmy_…)` and shows pass times as ISO 8601 UTC times ([changelog](/changelog/cli/#release-017))

## Synopsis

```sh
hgy community memberships [--state current|lapsed] [--after <cmy_id>] [--limit <1..=200>]
```

Global flags (`--server`, `--json`, …) are accepted too; see [Global flags](/cli/).

## Arguments and flags

- `--state current|lapsed` (optional) — Filter by membership state (`current` default, or `lapsed`).
- `--after <cmy_id>` (optional) — Pagination cursor returned by a previous page.
- `--limit <1..=200>` (optional) — Maximum memberships to return per page (default 50).

## Calls

- [`GET /v1/communities/memberships`](/api/community/list-community-memberships/)

## Output and exit codes

With `--json`, stdout is JSON; errors go to stderr as one JSON line in the [error envelope](/api/conventions/errors/). Exit codes `0`–`5` are listed on the [CLI overview](/cli/).
