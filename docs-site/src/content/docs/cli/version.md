---
title: "hgy version"
description: "Print the CLI version and cached server compatibility status (pass --check to refresh via GET /v1)."
kind: cli-command
status: stable
since: "release 0.1.6"
source: generated
---

Print the CLI version and cached server compatibility status (pass --check to refresh via GET /v1).

**Status:** stable · **Since:** release 0.1.6 or later · **Account:** none

**Needs:** release 0.1.6 or later ([check your version](/guides/versioning/#1-check-which-cli-you-have), [upgrade hgy](/start/quickstart/#install-the-cli))

**Changed in release 0.1.10:** Plain text labels cached output `(cached <time ago>; hgy version --check for live)` and stays strictly cache-only; `--check` caps its live probe at 3 seconds and isolates loopback test origins in the cache ([changelog](/changelog/cli/#release-0110))

## Synopsis

```sh
hgy version [--check]
```

Global flags (`--server`, `--json`, …) are accepted too; see [Global flags](/cli/).

## Arguments and flags

- `--check` (optional) — Refresh the cached server compatibility check with one accountless GET /v1.

## Output and exit codes

With `--json`, stdout is JSON; errors go to stderr as one JSON line in the [error envelope](/api/conventions/errors/). Exit codes `0`–`5` are listed on the [CLI overview](/cli/).
