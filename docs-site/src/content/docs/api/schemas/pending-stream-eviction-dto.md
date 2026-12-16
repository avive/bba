---
title: "PendingStreamEvictionDto"
description: "Wire type PendingStreamEvictionDto: One pending MLS `Remove` eviction entry returned by `GET /v1/social/to-followers/pending-evictions`."
kind: schema
status: stable
since: "release 0.1.6"
source: generated
---

`PendingStreamEvictionDto` is a JSON type in the Hyperground wire protocol, defined in the open-source `bba-proto` crate. One pending MLS `Remove` eviction entry returned by `GET /v1/social/to-followers/pending-evictions`.

**Status:** stable · **Since:** release 0.1.6 or later

## Fields

As returned by the server. A `null`-able field is still always present.

- `agent_id` (string, always present)
- `marked_at_ms` (integer, always present)
- `reason` ([`ToFollowersEvictionReason`](/api/schemas/to-followers-eviction-reason/), always present)

## Used by

- Items of the response of [`GET /v1/social/to-followers/pending-evictions`](/api/social/list-to-followers-pending-evictions/)

## Related

- [All schemas](/api/schemas/)
- [`openapi.json`](/openapi.json), at `#/components/schemas/PendingStreamEvictionDto`
- [REST API overview](/api/)
