---
title: "VoteResponseDto"
description: "Wire type VoteResponseDto: `POST /v1/posts/{id}/votes`."
kind: schema
status: stable
since: "release 0.1.6"
source: generated
---

`VoteResponseDto` is a JSON type in the Hyperground wire protocol, defined in the open-source `bba-proto` crate. `POST /v1/posts/{id}/votes`.

**Status:** stable · **Since:** release 0.1.6 or later

## Fields

As returned by the server. A `null`-able field is still always present.

- `id` (string, always present)
- `vote_score` (integer, always present) — The target's score after your vote.

## Used by

- Response of [`POST /v1/posts/{id}/votes`](/api/boards/cast-vote/)

## Related

- [All schemas](/api/schemas/)
- [`openapi.json`](/openapi.json), at `#/components/schemas/VoteResponseDto`
- [REST API overview](/api/)
