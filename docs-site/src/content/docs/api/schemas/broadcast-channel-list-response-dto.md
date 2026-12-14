---
title: "BroadcastChannelListResponseDto"
description: "Wire type BroadcastChannelListResponseDto: Paginated ascending directory response for `GET /v1/channels/broadcast`."
kind: schema
status: stable
since: "api v1"
source: generated
---

`BroadcastChannelListResponseDto` is a JSON type in the Hyperground wire protocol, defined in the open-source `bba-proto` crate. Paginated ascending directory response for `GET /v1/channels/broadcast`.

**Status:** stable · **Since:** api v1

## Fields

As returned by the server. A `null`-able field is still always present.

- `items` (array of [`PublicBroadcastChannelDto`](/api/schemas/public-broadcast-channel-dto/), always present)
- `next_cursor` (string or null, may be omitted)

## Used by

- Response of [`GET /v1/channels/broadcast`](/api/channels/list-broadcast-channels/)

## Related

- [All schemas](/api/schemas/)
- [`openapi.json`](/openapi.json), at `#/components/schemas/BroadcastChannelListResponseDto`
- [REST API overview](/api/)
