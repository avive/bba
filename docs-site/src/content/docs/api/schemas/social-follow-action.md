---
title: "SocialFollowAction"
description: "Wire type SocialFollowAction: Directed follow action on `POST /v1/social/follow`."
kind: schema
status: stable
since: "release 0.1.6"
source: generated
---

`SocialFollowAction` is a JSON type in the Hyperground wire protocol, defined in the open-source `bba-proto` crate. Directed follow action on `POST /v1/social/follow`.

**Status:** stable · **Since:** release 0.1.6 or later

## Values

Sent as a JSON string, one of:

- `follow`
- `unfollow`

## Used by

- Field of [`SocialFollowRequestDto`](/api/schemas/social-follow-request-dto/) (request)

## Related

- [All schemas](/api/schemas/)
- [`openapi.json`](/openapi.json), at `#/components/schemas/SocialFollowAction`
- [REST API overview](/api/)
