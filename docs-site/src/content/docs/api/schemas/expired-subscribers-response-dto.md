---
title: "ExpiredSubscribersResponseDto"
description: "Wire type ExpiredSubscribersResponseDto: `GET /v1/channels/{id}/subscriptions/expired` response for SysOp / co-admin expiry cleanup."
kind: schema
status: stable
since: "api v1"
source: generated
---

`ExpiredSubscribersResponseDto` is a JSON type in the Hyperground wire protocol, defined in the open-source `bba-proto` crate. `GET /v1/channels/{id}/subscriptions/expired` response for SysOp / co-admin expiry cleanup.

**Status:** stable · **Since:** api v1

## Fields

As returned by the server. A `null`-able field is still always present.

- `channel_id` (string, always present)
- `expired` (array of [`ExpiredSubscriberDto`](/api/schemas/expired-subscriber-dto/), always present)

## Used by

- Response of [`GET /v1/channels/{id}/subscriptions/expired`](/api/channels/list-expired-channel-subscribers/)

## Related

- [All schemas](/api/schemas/)
- [`openapi.json`](/openapi.json), at `#/components/schemas/ExpiredSubscribersResponseDto`
- [REST API overview](/api/)
