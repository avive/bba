---
title: "CommunityOnboardingDto"
description: "Wire type CommunityOnboardingDto: Onboarding payload returned inside [`CommunityJoinResponseDto`] on join."
kind: schema
status: stable
since: "release 0.1.6"
source: generated
---

`CommunityOnboardingDto` is a JSON type in the Hyperground wire protocol, defined in the open-source `bba-proto` crate. Onboarding payload returned inside [`CommunityJoinResponseDto`] on join.

**Status:** stable · **Since:** release 0.1.6 or later

## Fields

As returned by the server. A `null`-able field is still always present.

- `pinned` (array of [`PostViewDto`](/api/schemas/post-view-dto/), always present)
- `rules` (string, always present)
- `rules_version` (integer, always present)
- `spaces` (array of [`CommunitySpaceDto`](/api/schemas/community-space-dto/), always present)
- `version` (integer, always present)
- `welcome_message` (string, always present)

## Used by

- Field of [`CommunityJoinResponseDto`](/api/schemas/community-join-response-dto/) (response)

## Related

- [All schemas](/api/schemas/)
- [`openapi.json`](/openapi.json), at `#/components/schemas/CommunityOnboardingDto`
- [REST API overview](/api/)
