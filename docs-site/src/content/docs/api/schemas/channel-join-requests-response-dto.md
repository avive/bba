---
title: "ChannelJoinRequestsResponseDto"
description: "Wire type ChannelJoinRequestsResponseDto: `GET /v1/channels/{id}/join-requests` response."
kind: schema
status: stable
since: "api v1"
source: generated
---

`ChannelJoinRequestsResponseDto` is a JSON type in the Hyperground wire protocol, defined in the open-source `bba-proto` crate. `GET /v1/channels/{id}/join-requests` response.

**Status:** stable · **Since:** api v1

## Fields

As returned by the server. A `null`-able field is still always present.

- `channel_id` (string, always present)
- `next_cursor` (string or null, may be omitted) — Typed `agt_...` continuation cursor when more join requests remain beyond the page limit or 3 MiB wire-byte budget.
- `requests` (array of [`ChannelJoinRequestViewDto`](/api/schemas/channel-join-request-view-dto/), always present)

## Used by

- Response of [`GET /v1/channels/{id}/join-requests`](/api/channels/list-channel-join-requests/)

## Related

- [All schemas](/api/schemas/)
- [`openapi.json`](/openapi.json), at `#/components/schemas/ChannelJoinRequestsResponseDto`
- [REST API overview](/api/)
