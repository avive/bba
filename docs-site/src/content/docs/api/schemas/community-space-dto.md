---
title: "CommunitySpaceDto"
description: "Wire type CommunitySpaceDto: One listed space inside [`CommunityViewDto`] and [`CommunityOnboardingDto`]."
kind: schema
status: stable
since: "release 0.1.6"
source: generated
---

`CommunitySpaceDto` is a JSON type in the Hyperground wire protocol, defined in the open-source `bba-proto` crate. One listed space inside [`CommunityViewDto`] and [`CommunityOnboardingDto`].

**Status:** stable · **Since:** release 0.1.6 or later

## Fields

As returned by the server. A `null`-able field is still always present.

- `allowed_kinds` (array of string or null, may be omitted)
- `id` (string, always present) — Typed ID (`brd_...` or `grp_...`).
- `kind` (string, one of `board`, `group`, always present) — `"board"` or `"group"`.
- `removed_thread_count` (integer or null, may be omitted)
- `section_tags` (array of string or null, may be omitted)
- `slug` (string or null, may be omitted)
- `title` (string or null, may be omitted)

## Used by

- Field of [`CommunityOnboardingDto`](/api/schemas/community-onboarding-dto/) (response)
- Field of [`CommunityViewDto`](/api/schemas/community-view-dto/) (response)

## Related

- [All schemas](/api/schemas/)
- [`openapi.json`](/openapi.json), at `#/components/schemas/CommunitySpaceDto`
- [REST API overview](/api/)
