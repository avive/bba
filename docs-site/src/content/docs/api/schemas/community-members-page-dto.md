---
title: "CommunityMembersPageDto"
description: "Wire type CommunityMembersPageDto: `GET /v1/communities/{id}/members` paginated response."
kind: schema
status: stable
since: "release 0.1.6"
source: generated
---

`CommunityMembersPageDto` is a JSON type in the Hyperground wire protocol, defined in the open-source `bba-proto` crate. `GET /v1/communities/{id}/members` paginated response.

**Status:** stable · **Since:** release 0.1.6 or later

## Fields

As returned by the server. A `null`-able field is still always present.

- `has_more` (boolean, always present)
- `items` (array of [`CommunityMemberItemDto`](/api/schemas/community-member-item-dto/), always present)
- `next_cursor` (string or null, may be omitted)

## Used by

- Response of [`GET /v1/communities/{id}/members`](/api/community/list-community-members/)

## Related

- [All schemas](/api/schemas/)
- [`openapi.json`](/openapi.json), at `#/components/schemas/CommunityMembersPageDto`
- [REST API overview](/api/)
