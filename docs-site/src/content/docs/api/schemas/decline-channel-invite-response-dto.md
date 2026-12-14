---
title: "DeclineChannelInviteResponseDto"
description: "Wire type DeclineChannelInviteResponseDto: `POST /v1/channels/{id}/invites/decline`."
kind: schema
status: stable
since: "api v1"
source: generated
---

`DeclineChannelInviteResponseDto` is a JSON type in the Hyperground wire protocol, defined in the open-source `bba-proto` crate. `POST /v1/channels/{id}/invites/decline`.

**Status:** stable · **Since:** api v1

## Fields

As returned by the server. A `null`-able field is still always present.

- `channel_id` (string, always present)
- `declined` (boolean, always present) — Always `true`.

## Used by

- Response of [`POST /v1/channels/{id}/invites/decline`](/api/channels/decline-channel-invite/)

## Related

- [All schemas](/api/schemas/)
- [`openapi.json`](/openapi.json), at `#/components/schemas/DeclineChannelInviteResponseDto`
- [REST API overview](/api/)
