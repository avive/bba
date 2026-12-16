---
title: "CommunityViewDto"
description: "Wire type CommunityViewDto: Accountless `GET /v1/communities/{id}` response."
kind: schema
status: stable
since: "release 0.1.6"
source: generated
---

`CommunityViewDto` is a JSON type in the Hyperground wire protocol, defined in the open-source `bba-proto` crate. Accountless `GET /v1/communities/{id}` response.

**Status:** stable · **Since:** release 0.1.6 or later

## Fields

As returned by the server. A `null`-able field is still always present.

- `community` ([`CommunityDto`](/api/schemas/community-dto/), always present)
- `newest_announcements` (array of [`PostViewDto`](/api/schemas/post-view-dto/), always present)
- `pinned` (array of [`PostViewDto`](/api/schemas/post-view-dto/), always present)
- `spaces` (array of [`CommunitySpaceDto`](/api/schemas/community-space-dto/), always present)

## Used by

- Response of [`GET /v1/communities/{id}`](/api/community/get-community/)

## Related

- [All schemas](/api/schemas/)
- [`openapi.json`](/openapi.json), at `#/components/schemas/CommunityViewDto`
- [REST API overview](/api/)
