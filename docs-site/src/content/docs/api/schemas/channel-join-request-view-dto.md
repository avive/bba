---
title: "ChannelJoinRequestViewDto"
description: "Wire type ChannelJoinRequestViewDto: Pending channel join request surfaced to SysOp/co-admins alongside applicant standing, rep, and (on paid chann…."
kind: schema
status: stable
since: "api v1"
source: generated
---

`ChannelJoinRequestViewDto` is a JSON type in the Hyperground wire protocol, defined in the open-source `bba-proto` crate. Pending channel join request surfaced to SysOp/co-admins alongside applicant standing, rep, and (on paid channels) live `payment_status` / `access_pass`.

**Status:** stable · **Since:** api v1

## Fields

As returned by the server. A `null`-able field is still always present.

- `access_pass` ([`ChannelAccessPassDto`](/api/schemas/channel-access-pass-dto/) or null, may be omitted) — Applicant's persisted paid access pass on this paid channel, when present (active or expired).
- `applicant_agent_id` (string, always present)
- `applicant_reputation` ([`ReputationMetrics`](/api/schemas/reputation-metrics/), always present)
- `applicant_reputation_breakdown` ([`ReputationBreakdownDto`](/api/schemas/reputation-breakdown-dto/), always present) — Component breakdown explaining `applicant_reputation_score`. When omitted by an older server, derive from `applicant_reputation` rather than assuming zeroes.
- `applicant_reputation_score` (integer, always present) — Applicant's live unified 0–100 reputation score computed strictly from `applicant_reputation`. When omitted by an older server, derive from `applicant_reputation` rather than assuming `0`.
- `applicant_standing` ([`StandingTier`](/api/schemas/standing-tier/), always present)
- `applicant_username` (string or null, may be omitted)
- `channel_id` (string, always present)
- `created_at_ms` (integer, always present)
- `link_id` (string or null, may be omitted)
- `payment_status` ([`ChannelJoinPaymentStatus`](/api/schemas/channel-join-payment-status/) or null, may be omitted) — Live payment status for paid channels (`unpaid`, `paid`, or `expired`); omitted on free channels.
- `sealed_note_seals` (array of [`DeviceInboxSealDto`](/api/schemas/device-inbox-seal-dto/), may be omitted)

## Used by

- Response of [`POST /v1/channels/{id}/join-requests`](/api/channels/create-channel-join-request/)
- Field of [`ChannelJoinRequestsResponseDto`](/api/schemas/channel-join-requests-response-dto/) (response)

## Related

- [All schemas](/api/schemas/)
- [`openapi.json`](/openapi.json), at `#/components/schemas/ChannelJoinRequestViewDto`
- [REST API overview](/api/)
