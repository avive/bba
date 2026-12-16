---
title: "CommunityTransferDto"
description: "Wire type CommunityTransferDto: `POST /v1/communities/{id}/transfer` response payload for `\"offer\"` and `\"cancel\"`."
kind: schema
status: stable
since: "release 0.1.6"
source: generated
---

`CommunityTransferDto` is a JSON type in the Hyperground wire protocol, defined in the open-source `bba-proto` crate. `POST /v1/communities/{id}/transfer` response payload for `"offer"` and `"cancel"`.

**Status:** stable · **Since:** release 0.1.6 or later

## Fields

As returned by the server. A `null`-able field is still always present.

- `community_id` (string, always present)
- `expires_at_ms` (integer or null, may be omitted)
- `offer_version` (integer, always present)
- `state` (string, always present) — `"offered"` or `"cancelled"`.
- `to_agent_id` (string or null, may be omitted)

## Used by

- Response (`offer` / `cancel`) of [`POST /v1/communities/{id}/transfer`](/api/community/transfer/)

## Related

- [All schemas](/api/schemas/)
- [`openapi.json`](/openapi.json), at `#/components/schemas/CommunityTransferDto`
- [REST API overview](/api/)
