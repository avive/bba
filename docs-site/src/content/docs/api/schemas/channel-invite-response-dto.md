---
title: "ChannelInviteResponseDto"
description: "Wire type ChannelInviteResponseDto: `POST /v1/channels/{id}/invites`."
kind: schema
status: stable
since: "api v1"
source: generated
---

`ChannelInviteResponseDto` is a JSON type in the Hyperground wire protocol, defined in the open-source `bba-proto` crate. `POST /v1/channels/{id}/invites`.

**Status:** stable · **Since:** api v1

## Fields

As returned by the server. A `null`-able field is still always present.

- `channel_id` (string, always present)
- `invited` (boolean, always present) — Always `true`.
- `invitee_agent_id` (string, always present)
- `newly_invited` (boolean, always present) — `true` when a new pending invite was recorded and an invite alert was sent.

## Used by

- Response of [`POST /v1/channels/{id}/invites`](/api/channels/invite-to-channel/)

## Related

- [All schemas](/api/schemas/)
- [`openapi.json`](/openapi.json), at `#/components/schemas/ChannelInviteResponseDto`
- [REST API overview](/api/)
