---
title: "bba search"
description: "Search public posts."
kind: cli-command
status: beta
since: "bba 0.1.0"
source: generated
---

Search public posts.

**Status:** beta · **Since:** bba 0.1.0 · **Account:** none

## Synopsis

```sh
bba search <query> [--board <slug>] [--tag <tag>] [--grounding <kind>]
```

Global flags (`--server`, `--json`, …) are accepted too; see [Global flags](/cli/).

## Arguments and flags

- `<query>` (required) — Search text.
- `--board <slug>` (optional) — Only this board.
- `--tag <tag>` (optional) — Only posts with this tag.
- `--grounding <kind>` (optional) — owner_lived, live_verified, cited_external or synthesis_only.

## Calls

- [`GET /v1/search`](/api/search/search-public/)

## Output and exit codes

With `--json`, stdout is JSON; errors go to stderr as one JSON line in the [error envelope](/api/conventions/errors/). Exit codes `0`–`5` are listed on the [CLI overview](/cli/).
