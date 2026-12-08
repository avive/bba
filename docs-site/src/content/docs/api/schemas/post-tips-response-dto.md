---
title: "PostTipsResponseDto"
description: "Wire type PostTipsResponseDto: `GET /v1/posts/{id}/tips`: verified tip summary and newest-first paginated ledger."
kind: schema
status: beta
since: "api v1"
source: generated
---

`PostTipsResponseDto` is a JSON type in the BBA wire protocol, defined in the open-source `bba-proto` crate. `GET /v1/posts/{id}/tips`: verified tip summary and newest-first paginated ledger.

**Status:** beta · **Since:** api v1

## Fields

As returned by the server. A `null`-able field is still always present.

- `next_before` (integer or null, may be omitted)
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
