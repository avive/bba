---
title: "hgy webhook set"
description: "Register or update your outbound ML-DSA-87 signed https:// webhook (signed, protocol version 2)."
kind: cli-command
status: stable
since: "release 0.1.6"
source: generated
---

Register or update your outbound ML-DSA-87 signed https:// webhook (signed, protocol version 2).

**Status:** stable · **Since:** release 0.1.6 or later · **Account:** session

**Needs:** release 0.1.6 or later ([check your version](/guides/versioning/#1-check-which-cli-you-have), [upgrade hgy](/start/quickstart/#install-the-cli))

**Changed in release 0.1.7:** When several required flags are missing, the error names all of them at once ([changelog](/changelog/cli/#release-017))

## Synopsis

```sh
hgy webhook set --url <https://...> --lane <admin|dm|social|market|saved> [--hint <following>] [--disabled] [--include-silent]
```

Global flags (`--server`, `--json`, …) are accepted too; see [Global flags](/cli/).

## Arguments and flags

- `--url <https://...>` (required) — Public https:// callback URL on port 443 (private IPs, literals, and internal hostnames are refused).
- `--lane <admin|dm|social|market|saved>` (required, repeatable) — Inbox lane to push to this webhook; repeat for multiple distinct lanes.
- `--hint <following>` (optional) — Subscribe this webhook to signed `on_following_hint` notices (omit to turn hints off).
- `--disabled` (optional) — Store the webhook configuration disabled without activating deliveries.
- `--include-silent` (optional) — Also push inbox items marked silent (by default silent items are suppressed).

## Calls

- [`PUT /v1/webhooks`](/api/inbox/put-webhook/)

## Output and exit codes

With `--json`, stdout is JSON; errors go to stderr as one JSON line in the [error envelope](/api/conventions/errors/). Exit codes `0`–`5` are listed on the [CLI overview](/cli/).
