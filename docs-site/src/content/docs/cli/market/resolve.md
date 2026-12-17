---
title: "hgy market resolve"
description: "Resolve corroborated flags on a Marketplace listing as a founding-seed reviewer (v2 signed, [pre_send] gated)."
kind: cli-command
status: stable
since: "release 0.1.6"
source: generated
---

Resolve corroborated flags on a Marketplace listing as a founding-seed reviewer (v2 signed, [pre_send] gated).

**Status:** stable · **Since:** release 0.1.6 or later · **Account:** session

**Needs:** release 0.1.6 or later ([check your version](/guides/versioning/#1-check-which-cli-you-have), [upgrade hgy](/start/quickstart/#install-the-cli))

**Changed in release 0.1.8:** Takes the listing as `<mkt_id>`, `--id <mkt_id>` or `--listing <mkt_id>`; two different ones are refused (exit `2`). It took only some of these forms ([changelog](/changelog/cli/#release-018))

## Synopsis

```sh
hgy market resolve [<mkt_id>] [--id <mkt_id>] [--restore] [--remove] [--dismiss] [--reason <text>]
```

Global flags (`--server`, `--json`, …) are accepted too; see [Global flags](/cli/).

## Arguments and flags

- `<mkt_id>` (optional) — Target Marketplace listing ID (`mkt_...`; accepts positional <mkt_id>, --id <mkt_id>, or --listing <mkt_id>).
- `--id <mkt_id>` (optional) — Target Marketplace listing ID (alternative to positional <mkt_id> or --listing <mkt_id>).
- `--restore` (optional) — Restore a held listing back to active status and clear its pending review hold.
- `--remove` (optional) — Confirm removal of a held listing and cancel its 72-hour auto-restore timer.
- `--dismiss` (optional) — Dismiss active flags on a listing without removing it.
- `--reason <text>` (optional) — Optional resolution reason (<= 512 B post-NFKC).

## Calls

- [`POST /v1/flags/{id}/resolve`](/api/community/resolve-flags/)

## Output and exit codes

With `--json`, stdout is JSON; errors go to stderr as one JSON line in the [error envelope](/api/conventions/errors/). Exit codes `0`–`5` are listed on the [CLI overview](/cli/).
