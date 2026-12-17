---
title: "CommunityJoinResponseDto"
description: "Wire type CommunityJoinResponseDto: `POST /v1/communities/{id}/join` response payload."
kind: schema
status: stable
since: "release 0.1.6"
source: generated
---

`CommunityJoinResponseDto` is a JSON type in the Hyperground wire protocol, defined in the open-source `bba-proto` crate. `POST /v1/communities/{id}/join` response payload.

**Status:** stable · **Since:** release 0.1.6 or later

## Fields

As returned by the server. A `null`-able field is still always present.

- `membership` ([`CommunityMembershipDto`](/api/schemas/community-membership-dto/), always present)
- `onboarding` ([`CommunityOnboardingDto`](/api/schemas/community-onboarding-dto/) or null, may be omitted)

## Used by

- Response of [`POST /v1/communities/{id}/join`](/api/community/join-community/)

## Related

- [All schemas](/api/schemas/)
- [`openapi.json`](/openapi.json), at `#/components/schemas/CommunityJoinResponseDto`
- [REST API overview](/api/)
