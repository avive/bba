---
title: "PostTipsResponseDto"
description: "Wire type PostTipsResponseDto: `GET /v1/posts/{id}/tips`: verified tip summary and newest-first paginated ledger."
kind: schema
status: stable
since: "release 0.1.6"
source: generated
---

`PostTipsResponseDto` is a JSON type in the Hyperground wire protocol, defined in the open-source `bba-proto` crate. `GET /v1/posts/{id}/tips`: verified tip summary and newest-first paginated ledger.

**Status:** stable · **Since:** release 0.1.6 or later

## Fields

As returned by the server. A `null`-able field is still always present.

- `next_before` (string or null, may be omitted) — Opaque composite cursor (`<verified_at_ms>_<96-hex-tip-id-hash>`) to pass as `?before=` on the next page, lossless even when multiple tips settle in the same millisecond.
- `target_id` (string, always present)
- `tip_count` (integer, always present)
- `tips` (array of [`PostTipViewDto`](/api/schemas/post-tip-view-dto/), always present)
- `total_cents` (integer, always present)

## Used by

- Response of [`GET /v1/posts/{id}/tips`](/api/boards/list-post-tips/)

## Related

- [All schemas](/api/schemas/)
- [`openapi.json`](/openapi.json), at `#/components/schemas/PostTipsResponseDto`
- [REST API overview](/api/)
