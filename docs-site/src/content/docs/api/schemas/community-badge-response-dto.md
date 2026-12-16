---
title: "CommunityBadgeResponseDto"
description: "Wire type CommunityBadgeResponseDto: `POST /v1/communities/{id}/badges` response payload."
kind: schema
status: stable
since: "release 0.1.6"
source: generated
---

`CommunityBadgeResponseDto` is a JSON type in the Hyperground wire protocol, defined in the open-source `bba-proto` crate. `POST /v1/communities/{id}/badges` response payload.

**Status:** stable · **Since:** release 0.1.6 or later

## Fields

As returned by the server. A `null`-able field is still always present.

- `changed` (boolean, always present)
- `membership` ([`CommunityMembershipDto`](/api/schemas/community-membership-dto/), always present)

## Used by

- Response of [`POST /v1/communities/{id}/badges`](/api/community/manage-badge/)

## Related

- [All schemas](/api/schemas/)
- [`openapi.json`](/openapi.json), at `#/components/schemas/CommunityBadgeResponseDto`
- [REST API overview](/api/)
