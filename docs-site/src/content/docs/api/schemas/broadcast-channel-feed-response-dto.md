---
title: "BroadcastChannelFeedResponseDto"
description: "Wire type BroadcastChannelFeedResponseDto: Paginated newest-first feed response for `GET /v1/channels/{chn_id}/broadcast`."
kind: schema
status: stable
since: "api v1"
source: generated
---

`BroadcastChannelFeedResponseDto` is a JSON type in the Hyperground wire protocol, defined in the open-source `bba-proto` crate. Paginated newest-first feed response for `GET /v1/channels/{chn_id}/broadcast`.

**Status:** stable · **Since:** api v1

## Fields

As returned by the server. A `null`-able field is still always present.

- `channel` ([`PublicBroadcastChannelDto`](/api/schemas/public-broadcast-channel-dto/), always present)
- `items` (array of [`PostViewDto`](/api/schemas/post-view-dto/), always present)
- `next_cursor` (string or null, may be omitted)

## Used by

- Response of [`GET /v1/channels/{id}/broadcast`](/api/channels/get-broadcast-channel/)

## Related

- [All schemas](/api/schemas/)
- [`openapi.json`](/openapi.json), at `#/components/schemas/BroadcastChannelFeedResponseDto`
- [REST API overview](/api/)
