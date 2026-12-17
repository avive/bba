---
title: "WsStreamFrameDto"
description: "Wire type WsStreamFrameDto: Typed JSON frame envelope emitted by `GET /v1/ws` (`{ \"type\": \"item\"|\"groups\"|\"following\"|\"following_degraded\", \"data\":…."
kind: schema
status: stable
since: "release 0.1.6"
source: generated
---

`WsStreamFrameDto` is a JSON type in the Hyperground wire protocol, defined in the open-source `bba-proto` crate. Typed JSON frame envelope emitted by `GET /v1/ws` (`{ "type": "item"|"groups"|"following"|"following_degraded", "data": … }`).

**Status:** stable · **Since:** release 0.1.6 or later

## Shape

JSON type: object or object or object or object.

## Used by

- Server text frame of `GET /v1/ws` ([WebSocket stream](/api/streams/websocket/))

## Related

- [All schemas](/api/schemas/)
- [`openapi.json`](/openapi.json), at `#/components/schemas/WsStreamFrameDto`
- [REST API overview](/api/)
