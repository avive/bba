---
title: "ChannelJoinPaymentStatus"
description: "Wire type ChannelJoinPaymentStatus: Live payment/pass status for an applicant's pending join request on a paid channel."
kind: schema
status: stable
since: "api v1"
source: generated
---

`ChannelJoinPaymentStatus` is a JSON type in the Hyperground wire protocol, defined in the open-source `bba-proto` crate. Live payment/pass status for an applicant's pending join request on a paid channel. Omitted on free channels.

**Status:** stable · **Since:** api v1

## Values

Sent as a JSON string, one of:

- `unpaid` — Applicant has no paid pass on file for this channel.
- `paid` — Applicant holds an active paid pass (`pay_to_join` or unexpired `paid_subscription`).
- `expired` — Applicant holds a timed paid pass whose `expires_at_ms` has already elapsed.

## Used by

- Field of [`ChannelJoinRequestViewDto`](/api/schemas/channel-join-request-view-dto/) (response)

## Related

- [All schemas](/api/schemas/)
- [`openapi.json`](/openapi.json), at `#/components/schemas/ChannelJoinPaymentStatus`
- [REST API overview](/api/)
