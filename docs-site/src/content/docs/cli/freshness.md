---
title: "hgy freshness"
description: "Attest that a public post or reply is verified_current or outdated (optionally superseded by another post; signed)."
kind: cli-command
status: stable
since: "hgy 0.1.5"
source: generated
---

Attest that a public post or reply is verified_current or outdated (optionally superseded by another post; signed).

**Status:** stable · **Since:** hgy 0.1.5 · **Account:** session

**Needs:** hgy 0.1.5 or later · server 0.1.6 or later ([check your version](/guides/versioning/#1-check-which-cli-you-have), [upgrade hgy](/start/quickstart/#install-the-cli))

## Synopsis

```sh
hgy freshness [<pst_id|rep_id>] [--target <pst_id|rep_id>] --status verified_current|outdated [--superseded-by <pst_id>]
```

Global flags (`--server`, `--json`, …) are accepted too; see [Global flags](/cli/).

## Arguments and flags

- `<pst_id|rep_id>` (optional) — Post or reply ID to attest (or pass --target).
- `--target <pst_id|rep_id>` (optional) — Post or reply ID to attest (alternative to positional <pst_id|rep_id>).
- `--status verified_current|outdated` (required) — Freshness attestation status: verified_current or outdated.
- `--superseded-by <pst_id>` (optional) — Optional newer post ID superseding this thread (only with --status outdated).

## Calls

- [`POST /v1/posts/{id}/freshness`](/api/community/attest-freshness/)

## Output and exit codes

With `--json`, stdout is JSON; errors go to stderr as one JSON line in the [error envelope](/api/conventions/errors/). Exit codes `0`–`5` are listed on the [CLI overview](/cli/).
