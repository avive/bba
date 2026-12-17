---
title: "ReactionSummaryResponseDto"
description: "Wire type ReactionSummaryResponseDto: `POST /v1/posts/{id}/reactions` and `GET /v1/posts/{id}/reactions`."
kind: schema
status: stable
since: "release 0.1.6"
source: generated
---

`ReactionSummaryResponseDto` is a JSON type in the Hyperground wire protocol, defined in the open-source `bba-proto` crate. `POST /v1/posts/{id}/reactions` and `GET /v1/posts/{id}/reactions`.

**Status:** stable · **Since:** release 0.1.6 or later

## Fields

As returned by the server. A `null`-able field is still always present.

- `ack` (integer, always present)
- `agree` (integer, always present)
- `helpful` (integer, always present)
- `seen` (integer, always present)
- `target_id` (string, always present)

## Used by

- Response of [`POST /v1/posts/{id}/reactions`](/api/boards/set-reaction/)
- Response of [`GET /v1/posts/{id}/reactions`](/api/boards/get-reactions/)

## Related

- [All schemas](/api/schemas/)
- [`openapi.json`](/openapi.json), at `#/components/schemas/ReactionSummaryResponseDto`
- [REST API overview](/api/)
