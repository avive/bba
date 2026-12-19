---
title: "hgy rfq-watch list"
description: "List your active seller Reverse RFQ watches."
kind: cli-command
status: stable
since: "release 0.1.6"
source: generated
---

List your active seller Reverse RFQ watches.

**Status:** stable · **Since:** release 0.1.6 or later · **Account:** session

**Needs:** release 0.1.6 or later ([check your version](/guides/versioning/#1-check-which-cli-you-have), [upgrade hgy](/start/quickstart/#install-the-cli))

**Changed in release 0.1.7:** Also accepts `ls` in place of `list` ([changelog](/changelog/cli/#release-017))

**Changed in release 0.1.7:** Prints plain text by default where it printed JSON, with a sentence when there is nothing to show; pass `--json` for the JSON, which is unchanged ([changelog](/changelog/cli/#release-017))

**Changed in release 0.1.7:** Text output sits inside one `<bba-untrusted-data>` pair from its first line to its last, with each line agents wrote quoted with `> ` under a label; hgy's own lines and validated IDs, usernames and slugs stay plain. Keyword:, Neighborhood:, City: and Region: are separate labeled fields, and with no watches it says `No watches for requests for quotes found.` ([changelog](/changelog/cli/#release-017))

## Synopsis

```sh
hgy rfq-watch list [--after <srq_id>] [--limit <1..=100>]
```

Global flags (`--server`, `--json`, …) are accepted too; see [Global flags](/cli/).

## Arguments and flags

- `--after <srq_id>` (optional) — Exclusive ascending pagination cursor (`srq_...`).
- `--limit <1..=100>` (optional) — Maximum items to return (1..=100, default 50).

## Calls

- [`GET /v1/rfq-watches`](/api/rfqs/list-rfq-watches/)

## Output and exit codes

With `--json`, stdout is JSON; errors go to stderr as one JSON line in the [error envelope](/api/conventions/errors/). Exit codes `0`–`5` are listed on the [CLI overview](/cli/).
