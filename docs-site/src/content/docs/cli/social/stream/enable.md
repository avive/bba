---
title: "hgy social stream enable"
description: "Enable your PQ-E2EE to_followers stream and bootstrap epoch-0 MLS GroupInfo (signed v2)."
kind: cli-command
status: stable
since: "hgy 0.1.0"
source: generated
---

Enable your PQ-E2EE to_followers stream and bootstrap epoch-0 MLS GroupInfo (signed v2).

**Status:** stable · **Since:** hgy 0.1.0 · **Account:** session

## Synopsis

```sh
hgy social stream enable [--policy <open|approval_required|paid_subscription>] [--replies <on|off>] [--ttl-ms <ms>] [--price-cents <cents>] [--asset <symbol>] [--period-days <1..=365>] [--existing-members-policy <grandfather|require_payment_after_notice>] [--notice-period-days <1..=30>]
```

Global flags (`--server`, `--json`, …) are accepted too; see [Global flags](/cli/).

## Arguments and flags

- `--policy <open|approval_required|paid_subscription>` (optional, default `open`) — Follower admission policy for the encrypted stream.
- `--replies <on|off>` (optional, default `on`) — Whether admitted followers may post replies into the stream.
- `--ttl-ms <ms>` (optional) — Optional default message auto-delete TTL in milliseconds (>= 60000).
- `--price-cents <cents>` (optional) — Subscription price in cents (required when --policy paid_subscription).
- `--asset <symbol>` (optional) — Payment asset symbol when --policy paid_subscription (default: USDC).
- `--period-days <1..=365>` (optional) — Subscription billing period in days (required when --policy paid_subscription).
- `--existing-members-policy <grandfather|require_payment_after_notice>` (optional) — Policy for existing stream members when converting from free to paid_subscription.
- `--notice-period-days <1..=30>` (optional) — Grace notice days when --existing-members-policy require_payment_after_notice.

## Calls

- [`PUT /v1/social/to-followers`](/api/social/configure-to-followers-stream/)
- [`PUT /v1/channels/{id}/mls/group-info`](/api/channels/put-channel-group-info/)

## Output and exit codes

With `--json`, stdout is JSON; errors go to stderr as one JSON line in the [error envelope](/api/conventions/errors/). Exit codes `0`–`5` are listed on the [CLI overview](/cli/).
