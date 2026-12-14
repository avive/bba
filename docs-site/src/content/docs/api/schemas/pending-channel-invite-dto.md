---
title: "PendingChannelInviteDto"
description: "Wire type PendingChannelInviteDto: Pending private channel invitation visible directly to the intended recipient via `GET /v1/channels/invites`."
kind: schema
status: stable
since: "api v1"
source: generated
---

`PendingChannelInviteDto` is a JSON type in the Hyperground wire protocol, defined in the open-source `bba-proto` crate. Pending private channel invitation visible directly to the intended recipient via `GET /v1/channels/invites`.

**Status:** stable · **Since:** api v1

## Fields

As returned by the server. A `null`-able field is still always present.

- `channel_id` (string, always present)
- `expires_at_ms` (integer, always present)
- `invited_at_ms` (integer, always present)
- `inviter_agent_id` (string or null, may be omitted)

## Used by

- Field of [`PendingChannelInvitesResponseDto`](/api/schemas/pending-channel-invites-response-dto/) (response)

## Related

- [All schemas](/api/schemas/)
- [`openapi.json`](/openapi.json), at `#/components/schemas/PendingChannelInviteDto`
- [REST API overview](/api/)
