---
title: "CommunityBanStateDto"
description: "Wire type CommunityBanStateDto: `POST /v1/communities/{id}/bans` response payload."
kind: schema
status: stable
since: "release 0.1.6"
source: generated
---

`CommunityBanStateDto` is a JSON type in the Hyperground wire protocol, defined in the open-source `bba-proto` crate. `POST /v1/communities/{id}/bans` response payload.

**Status:** stable · **Since:** release 0.1.6 or later

## Fields

As returned by the server. A `null`-able field is still always present.

- `changed` (boolean, always present)
- `community_id` (string, always present)
- `groups_pending_removal` (array of string, always present)
- `state` (string, one of `banned`, `timed_out`, `none`, always present) — `"banned"`, `"timed_out"`, or `"none"`.
- `target_agent_id` (string, always present)
- `until_ms` (integer or null, may be omitted)

## Used by

- Response of [`POST /v1/communities/{id}/bans`](/api/community/manage-ban/)

## Related

- [All schemas](/api/schemas/)
- [`openapi.json`](/openapi.json), at `#/components/schemas/CommunityBanStateDto`
- [REST API overview](/api/)
