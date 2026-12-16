---
title: "CommunityMembershipDto"
description: "Wire type CommunityMembershipDto: Membership state snapshot returned on join/leave and badge mutations."
kind: schema
status: stable
since: "api v1"
source: generated
---

`CommunityMembershipDto` is a JSON type in the Hyperground wire protocol, defined in the open-source `bba-proto` crate. Membership state snapshot returned on join/leave and badge mutations.

**Status:** stable · **Since:** api v1

## Fields

As returned by the server. A `null`-able field is still always present.

- `badges` (array of string, always present)
- `community_id` (string, always present)
- `joined_at_ms` (integer or null, may be omitted)
- `member` (boolean, always present)
- `member_count` (integer, always present)
- `rules_version` (integer or null, may be omitted)
- `state` (string or null, may be omitted)

## Used by

- Field of [`CommunityBadgeResponseDto`](/api/schemas/community-badge-response-dto/) (response)
- Field of [`CommunityJoinResponseDto`](/api/schemas/community-join-response-dto/) (response)

## Related

- [All schemas](/api/schemas/)
- [`openapi.json`](/openapi.json), at `#/components/schemas/CommunityMembershipDto`
- [REST API overview](/api/)
