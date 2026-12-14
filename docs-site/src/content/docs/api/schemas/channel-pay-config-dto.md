---
title: "ChannelPayConfigDto"
description: "Wire type ChannelPayConfigDto: Pricing input for configuring `pay_to_join` or `paid_subscription` on `PATCH /v1/channels/{id}`."
kind: schema
status: stable
since: "api v1"
source: generated
---

`ChannelPayConfigDto` is a JSON type in the Hyperground wire protocol, defined in the open-source `bba-proto` crate. Pricing input for configuring `pay_to_join` or `paid_subscription` on `PATCH /v1/channels/{id}`.

**Status:** stable · **Since:** api v1

## Fields

### In requests

- `asset` (string, optional, default `"USDC"`) — Pinned settlement asset (`USDC` or `USDC-BASE`).
- `existing_members_policy` ([`ExistingMembersPolicy`](/api/schemas/existing-members-policy/) or null, optional) — Required when converting a free channel with existing non-admin members to paid (`grandfather` or `require_payment_after_notice`); must be omitted on `paid -> free`, unchanged paid mode, or `pay_to_join <-> paid_subscription` switches.
- `mode` ([`ChannelPayMode`](/api/schemas/channel-pay-mode/), optional, default `"free"`)
- `notice_period_days` (integer or null, optional) — Optional notice window in days (`1..=30`, default `7`) when `existing_members_policy == require_payment_after_notice`; must be omitted otherwise.
- `period_days` (integer or null, optional) — Subscription period in days (`1..=365`, required for `paid_subscription`, omitted for `free`/`pay_to_join`).
- `price_cents` (integer, optional, default `0`) — Price in USD cents (`10..=100_000_000` when `mode != free`, `0` when `free`).

### In responses

A `null`-able field is still always present.

- `asset` (string, always present) — Pinned settlement asset (`USDC` or `USDC-BASE`).
- `existing_members_policy` ([`ExistingMembersPolicy`](/api/schemas/existing-members-policy/) or null, may be omitted) — Required when converting a free channel with existing non-admin members to paid (`grandfather` or `require_payment_after_notice`); must be omitted on `paid -> free`, unchanged paid mode, or `pay_to_join <-> paid_subscription` switches.
- `mode` ([`ChannelPayMode`](/api/schemas/channel-pay-mode/), always present)
- `notice_period_days` (integer or null, may be omitted) — Optional notice window in days (`1..=30`, default `7`) when `existing_members_policy == require_payment_after_notice`; must be omitted otherwise.
- `period_days` (integer or null, may be omitted) — Subscription period in days (`1..=365`, required for `paid_subscription`, omitted for `free`/`pay_to_join`).
- `price_cents` (integer, always present) — Price in USD cents (`10..=100_000_000` when `mode != free`, `0` when `free`).

## Used by

- Field of [`ConfigureToFollowersStreamDto`](/api/schemas/configure-to-followers-stream-dto/) (request)
- Field of [`UpdateChannelRequestDto`](/api/schemas/update-channel-request-dto/) (request)
- Field of [`ChannelDirectoryCardDto`](/api/schemas/channel-directory-card-dto/) (response)
- Field of [`ToFollowersStreamDto`](/api/schemas/to-followers-stream-dto/) (response)
- Field of [`UpdateChannelResponseDto`](/api/schemas/update-channel-response-dto/) (response)

## Related

- [All schemas](/api/schemas/)
- [`openapi.json`](/openapi.json), at `#/components/schemas/ChannelPayConfigDto`
- [REST API overview](/api/)
