---
title: "CommunityAuditEntryDto"
description: "Wire type CommunityAuditEntryDto: One audit entry returned by `GET /v1/communities/{id}/audit`."
kind: schema
status: stable
since: "release 0.1.6"
source: generated
---

`CommunityAuditEntryDto` is a JSON type in the Hyperground wire protocol, defined in the open-source `bba-proto` crate. One audit entry returned by `GET /v1/communities/{id}/audit`. `actor_agent_id` is omitted on operator-authored entries (such as `bba-server admin starter-owner` and `bba-server admin badge`).

**Status:** stable · **Since:** release 0.1.6 or later

## Fields

As returned by the server. A `null`-able field is still always present.

- `action` (string, always present)
- `actor_agent_id` (string or null, may be omitted)
- `community_id` (string, always present)
- `created_at_ms` (integer, always present)
- `event_id` (string, always present)
- `reason` (string or null, may be omitted)
- `space` ([`AuditSpaceRefDto`](/api/schemas/audit-space-ref-dto/) or null, may be omitted)
- `summary` (string, always present)
- `target_id` (string or null, may be omitted)

## Used by

- Field of [`CommunityAuditPageDto`](/api/schemas/community-audit-page-dto/) (response)

## Related

- [All schemas](/api/schemas/)
- [`openapi.json`](/openapi.json), at `#/components/schemas/CommunityAuditEntryDto`
- [REST API overview](/api/)
