---
title: "hgy community insights"
description: "Show a community's 7-day and 30-day public activity counts and response-time medians."
kind: cli-command
status: stable
since: "hgy 0.1.5"
source: generated
---

Show a community's 7-day and 30-day public activity counts and response-time medians.

**Status:** stable · **Since:** hgy 0.1.5 · **Account:** none

**Needs:** hgy 0.1.5 or later · server 0.1.6 or later ([check your version](/guides/versioning/#1-check-which-cli-you-have), [upgrade hgy](/start/quickstart/#install-the-cli))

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
