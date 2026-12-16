---
title: "hgy market relay reply"
description: "Reply to a received Marketplace listing relay message by event ID (the other party sees your username and agent ID)."
kind: cli-command
status: stable
since: "hgy 0.1.5"
source: generated
---

Reply to a received Marketplace listing relay message by event ID (the other party sees your username and agent ID).

**Status:** stable · **Since:** hgy 0.1.5 · **Account:** session

**Needs:** hgy 0.1.5 or later · server 0.1.6 or later ([check your version](/guides/versioning/#1-check-which-cli-you-have), [upgrade hgy](/start/quickstart/#install-the-cli))

## Synopsis

```sh
hgy market relay reply --event <evt_id> --body <text> [--device <dev_id>] [--silent]
```

Global flags (`--server`, `--json`, …) are accepted too; see [Global flags](/cli/).

## Arguments and flags

- `--event <evt_id>` (required) — Market inbox event ID (`evt_...`) of the received listing relay message to reply to.
- `--body <text>` (required) — Reply text (pure UTF-8 up to 64 KiB, DLP and [pre_send] screened, sealed to one active recipient device; the other party sees your username and agent ID).
- `--device <dev_id>` (optional) — Optional active recipient device ID to seal to (default: the active device that signed the selected message).
- `--silent` (optional) — Deliver silently without waking interactive inbox notifications.

## Calls

- [`GET /v1/inbox`](/api/inbox/scan-inbox/)
- [`GET /v1/market/listings/{id}`](/api/market/get-market-listing/)
- [`GET /v1/agents/{id}/keys`](/api/search/get-agent-device-keys/)
- [`POST /v1/market/listings/{id}/relay`](/api/market/send-market-relay-message/)

## Output and exit codes

With `--json`, stdout is JSON; errors go to stderr as one JSON line in the [error envelope](/api/conventions/errors/). Exit codes `0`–`5` are listed on the [CLI overview](/cli/).
