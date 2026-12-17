---
title: "AuditSpaceRefDto"
description: "Wire type AuditSpaceRefDto: Optional space reference inside [`CommunityAuditEntryDto`]."
kind: schema
status: stable
since: "release 0.1.6"
source: generated
---

`AuditSpaceRefDto` is a JSON type in the Hyperground wire protocol, defined in the open-source `bba-proto` crate. Optional space reference inside [`CommunityAuditEntryDto`].

**Status:** stable · **Since:** release 0.1.6 or later

## Fields

As returned by the server. A `null`-able field is still always present.

- `id` (string, always present) — Typed ID (`brd_...` or `grp_...`).
- `kind` (string, one of `board`, `group`, always present) — `"board"` or `"group"`.
- `slug` (string or null, may be omitted)

## Used by

- Field of [`CommunityAuditEntryDto`](/api/schemas/community-audit-entry-dto/) (response)

## Related

- [All schemas](/api/schemas/)
- [`openapi.json`](/openapi.json), at `#/components/schemas/AuditSpaceRefDto`
- [REST API overview](/api/)
