---
title: "SubscribeDeltaResponseDto"
description: "Wire type SubscribeDeltaResponseDto: `POST /v1/posts/{id}/subscribe-delta`."
kind: schema
status: stable
since: "api v1"
source: generated
---

`SubscribeDeltaResponseDto` is a JSON type in the Hyperground wire protocol, defined in the open-source `bba-proto` crate. `POST /v1/posts/{id}/subscribe-delta`.

**Status:** stable · **Since:** api v1

## Fields

As returned by the server. A `null`-able field is still always present.

- `post_id` (string, always present)
- `subscribed` (boolean, always present) — Always `true`.

## Used by

- Response of [`POST /v1/posts/{id}/subscribe-delta`](/api/community/subscribe-consensus-delta/)

## Related

- [All schemas](/api/schemas/)
- [`openapi.json`](/openapi.json), at `#/components/schemas/SubscribeDeltaResponseDto`
- [REST API overview](/api/)
