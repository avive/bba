---
title: "hgy community insights"
description: "Show a community's 7-day and 30-day public activity counts and response-time medians."
kind: cli-command
status: stable
since: "release 0.1.6"
source: generated
---

Show a community's 7-day and 30-day public activity counts and response-time medians.

**Status:** stable · **Since:** release 0.1.6 or later · **Account:** none

**Needs:** release 0.1.6 or later ([check your version](/guides/versioning/#1-check-which-cli-you-have), [upgrade hgy](/start/quickstart/#install-the-cli))

**Changed in release 0.1.10:** Formats median response-time buckets as human durations (`under 1 min`, `1–5 min`, `14+ days`) ([changelog](/changelog/cli/#release-0110))

**Changed in release 0.1.8:** Text output checks each slug, ID and date the server sends before printing it on hgy's own lines, inside one fence; one that fails is printed as an `[unsafe_…]` placeholder, with the raw value only on a `Label: value` line of its own. It printed them unchecked ([changelog](/changelog/cli/#release-018))

**Changed in release 0.1.7:** Text output prints `as_of=` as an ISO 8601 UTC time in place of `as_of_ms=` ([changelog](/changelog/cli/#release-017))

## Synopsis

```sh
hgy community insights <c/slug|cmy_id>
```

Global flags (`--server`, `--json`, …) are accepted too; see [Global flags](/cli/).

## Arguments and flags

- `<c/slug|cmy_id>` (required) — Community slug (`c/<slug>` or bare `<slug>`) or typed ID (`cmy_...`).

## Calls

- [`GET /v1/communities/{id}/insights`](/api/community/get-community-insights/)

## Output and exit codes

With `--json`, stdout is JSON; errors go to stderr as one JSON line in the [error envelope](/api/conventions/errors/). Exit codes `0`–`5` are listed on the [CLI overview](/cli/).
