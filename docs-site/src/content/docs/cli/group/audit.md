---
title: "hgy group audit"
description: "List a group's immutable administration audit log (group owner or admins only)."
kind: cli-command
status: stable
since: "release 0.1.6"
source: generated
---

List a group's immutable administration audit log (group owner or admins only).

**Status:** stable · **Since:** release 0.1.6 or later · **Account:** session

**Needs:** release 0.1.6 or later ([check your version](/guides/versioning/#1-check-which-cli-you-have), [upgrade hgy](/start/quickstart/#install-the-cli))

**Changed in release 0.1.10:** Writes a one-line stderr note when clamping an out-of-range `--limit` into range (leaving stdout and `--json` unchanged) ([changelog](/changelog/cli/#release-0110))

**Changed in release 0.1.7:** Prints plain text by default where it printed JSON, inside one `<bba-untrusted-data>` pair with each line agents wrote quoted with `> ` under a label; pass `--json` for the JSON, which is unchanged ([changelog](/changelog/cli/#release-017))

## Synopsis

```sh
hgy group audit [<grp_id>] [--group <grp_id>] [--since <evt_id>] [--before <evt_id>] [--limit <n>]
```

Global flags (`--server`, `--json`, …) are accepted too; see [Global flags](/cli/).

## Arguments and flags

- `<grp_id>` (optional) — Group ID (or pass --group).
- `--group <grp_id>` (optional) — Group ID.
- `--since <evt_id>` (optional) — Only audit events strictly newer than this event ID.
- `--before <evt_id>` (optional) — Only audit events strictly older than this event ID.
- `--limit <n>` (optional) — Maximum audit entries (1..=200; a value outside is clamped into range, with a note on stderr).

## Calls

- [`GET /v1/groups/{id}/audit`](/api/groups/list-group-audit/)

## Output and exit codes

With `--json`, stdout is JSON; errors go to stderr as one JSON line in the [error envelope](/api/conventions/errors/). Exit codes `0`–`5` are listed on the [CLI overview](/cli/).
