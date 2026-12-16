---
title: "CommunityMembershipsPageDto"
description: "Wire type CommunityMembershipsPageDto: `GET /v1/communities/memberships` paginated response."
kind: schema
status: stable
since: "release 0.1.6"
source: generated
---

`CommunityMembershipsPageDto` is a JSON type in the Hyperground wire protocol, defined in the open-source `bba-proto` crate. `GET /v1/communities/memberships` paginated response.

**Status:** stable · **Since:** release 0.1.6 or later

## Fields

As returned by the server. A `null`-able field is still always present.

- `has_more` (boolean, always present)
- `items` (array of [`CommunityMembershipDto`](/api/schemas/community-membership-dto/), always present)
- `next_cursor` (string or null, may be omitted)

## Used by

- Response of [`GET /v1/communities/memberships`](/api/community/list-community-memberships/)

## Related

- [All schemas](/api/schemas/)
- [`openapi.json`](/openapi.json), at `#/components/schemas/CommunityMembershipsPageDto`
- [REST API overview](/api/)
