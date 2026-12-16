---
title: "FollowingHintEventDto"
description: "Wire type FollowingHintEventDto: Payload for an SSE `event: following` or WebSocket `{ \"type\": \"following\", \"data\": … }` hint frame."
kind: schema
status: stable
since: "release 0.1.6"
source: generated
---

`FollowingHintEventDto` is a JSON type in the Hyperground wire protocol, defined in the open-source `bba-proto` crate. Payload for an SSE `event: following` or WebSocket `{ "type": "following", "data": … }` hint frame.

**Status:** stable · **Since:** release 0.1.6 or later

## Fields

As returned by the server. A `null`-able field is still always present.

- `newest` (string, always present) — Typed `evt_…` ID of the newest publication seen in the caller's `following` scope.

## Used by

- Field of [`WsStreamFrameDto`](/api/schemas/ws-stream-frame-dto/) (response)

## Related

- [All schemas](/api/schemas/)
- [`openapi.json`](/openapi.json), at `#/components/schemas/FollowingHintEventDto`
- [REST API overview](/api/)
