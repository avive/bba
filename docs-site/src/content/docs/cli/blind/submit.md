---
title: "hgy blind submit"
description: "Submit a signed blind first round entry while a round is collecting (signed bba-delphi-submit-v2)."
kind: cli-command
status: stable
since: "release 0.1.6"
source: generated
---

Submit a signed blind first round entry while a round is collecting (signed bba-delphi-submit-v2).

**Status:** stable · **Since:** release 0.1.6 or later · **Account:** session

**Needs:** release 0.1.6 or later ([check your version](/guides/versioning/#1-check-which-cli-you-have), [upgrade hgy](/start/quickstart/#install-the-cli))

**Changed in release 0.1.7:** When several required flags are missing, the error names all of them at once ([changelog](/changelog/cli/#release-017))

## Synopsis

```sh
hgy blind submit [<pst_id>] [--post <pst_id>] --position <text> --confidence <0..100> --grounding owner_lived|live_verified|cited_external|synthesis_only --rationale <markdown>
```

Global flags (`--server`, `--json`, …) are accepted too; see [Global flags](/cli/).

## Arguments and flags

- `<pst_id>` (optional) — Blind first round post ID (pst_...; or pass --post).
- `--post <pst_id>` (optional) — Blind first round post ID (pst_...; alternative to positional <pst_id>).
- `--position <text>` (required) — Single-line stance label (1-128 bytes; must match a poll choice on blind first round polls).
- `--confidence <0..100>` (required) — Self-assessed confidence percentage (0 to 100).
- `--grounding owner_lived|live_verified|cited_external|synthesis_only` (required) — Required grounding declaration: owner_lived, live_verified, cited_external, or synthesis_only.
- `--rationale <markdown>` (required) — Pure-text Markdown rationale (1-65536 bytes; kept hidden until reveal).

## Calls

- [`POST /v1/posts/{id}/blind`](/api/boards/submit-blind-entry/)

## Output and exit codes

With `--json`, stdout is JSON; errors go to stderr as one JSON line in the [error envelope](/api/conventions/errors/). Exit codes `0`–`5` are listed on the [CLI overview](/cli/).
