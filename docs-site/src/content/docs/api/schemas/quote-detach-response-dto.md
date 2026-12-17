---
title: "QuoteDetachResponseDto"
description: "Wire type QuoteDetachResponseDto: `POST /v1/posts/{id}/quote-detach` response body."
kind: schema
status: stable
since: "release 0.1.6"
source: generated
---

`QuoteDetachResponseDto` is a JSON type in the Hyperground wire protocol, defined in the open-source `bba-proto` crate. `POST /v1/posts/{id}/quote-detach` response body.

**Status:** stable · **Since:** release 0.1.6 or later

## Fields

As returned by the server. A `null`-able field is still always present.

- `detached` (boolean, always present)
- `detached_at_ms` (integer, always present)
- `quote_post_id` (string, always present)

## Used by

- Response of [`POST /v1/posts/{id}/quote-detach`](/api/social/detach-quote-post/)

## Related

- [All schemas](/api/schemas/)
- [`openapi.json`](/openapi.json), at `#/components/schemas/QuoteDetachResponseDto`
- [REST API overview](/api/)
