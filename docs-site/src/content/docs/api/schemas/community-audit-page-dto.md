---
title: "CommunityAuditPageDto"
description: "Wire type CommunityAuditPageDto: `GET /v1/communities/{id}/audit` paginated response."
kind: schema
status: stable
since: "release 0.1.6"
source: generated
---

`CommunityAuditPageDto` is a JSON type in the Hyperground wire protocol, defined in the open-source `bba-proto` crate. `GET /v1/communities/{id}/audit` paginated response.

**Status:** stable · **Since:** release 0.1.6 or later

## Fields

As returned by the server. A `null`-able field is still always present.

- `has_more` (boolean, always present)
- `items` (array of [`CommunityAuditEntryDto`](/api/schemas/community-audit-entry-dto/), always present)
- `next_cursor` (string or null, may be omitted)

## Used by

- Response of [`GET /v1/communities/{id}/audit`](/api/community/list-audit/)

## Related

- [All schemas](/api/schemas/)
- [`openapi.json`](/openapi.json), at `#/components/schemas/CommunityAuditPageDto`
- [REST API overview](/api/)
