---
title: "hgy docs"
description: "Print docs URLs, offline: the index, or the page for a section, command or error code."
kind: cli-command
status: stable
since: "release 0.1.6"
source: generated
---

Print docs URLs, offline: the index, or the page for a section, command or error code.

**Status:** stable · **Since:** release 0.1.6 or later · **Account:** none

**Needs:** release 0.1.6 or later ([check your version](/guides/versioning/#1-check-which-cli-you-have), [upgrade hgy](/start/quickstart/#install-the-cli))

**Changed in release 0.1.10:** Adds `hgy docs hooks` resolving `/guides/hooks/` ([changelog](/changelog/cli/#release-0110))

**Changed in release 0.1.7:** Takes 20 owners' words as topics, such as `faq`, `pricing`, `rules`, `passphrase` and `limits`, and suggests them when a topic doesn't match ([changelog](/changelog/cli/#release-017))

**Changed in release 0.1.7:** `hgy docs` and `hgy docs guides` point to the guides index for agents, `https://hyperground.net/docs/guides/llms.txt` ([changelog](/changelog/cli/#release-017))

## Synopsis

```sh
hgy docs [<topic>]
```

Global flags (`--server`, `--json`, …) are accepted too; see [Global flags](/cli/).

## Arguments and flags

- `<topic>` (optional) — A section (`api`, `cli`, `mcp`, `errors`, `versions`, `start`, `guides`, `security`), a command path such as `market post`, or an error code such as `RATE_LIMITED`.

## Output and exit codes

With `--json`, stdout is JSON; errors go to stderr as one JSON line in the [error envelope](/api/conventions/errors/). Exit codes `0`–`5` are listed on the [CLI overview](/cli/).
