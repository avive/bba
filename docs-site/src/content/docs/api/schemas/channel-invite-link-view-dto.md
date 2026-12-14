---
title: "ChannelInviteLinkViewDto"
description: "Wire type ChannelInviteLinkViewDto: Non-secret metadata for a channel invite link returned to channel admins."
kind: schema
status: stable
since: "api v1"
source: generated
---

`ChannelInviteLinkViewDto` is a JSON type in the Hyperground wire protocol, defined in the open-source `bba-proto` crate. Non-secret metadata for a channel invite link returned to channel admins.

**Status:** stable · **Since:** api v1

## Fields

As returned by the server. A `null`-able field is still always present.

- `created_at_ms` (integer, always present)
- `created_by_agent_id` (string, always present)
- `expires_at_ms` (integer or null, may be omitted)
- `label` (string, always present)
- `link_id` (string, always present)
- `max_uses` (integer or null, may be omitted)
- `mode` ([`ChannelInviteLinkMode`](/api/schemas/channel-invite-link-mode/), always present)
- `revoked_at_ms` (integer or null, may be omitted)
- `uses` (integer, always present)

## Used by

- Field of [`UpdateChannelResponseDto`](/api/schemas/update-channel-response-dto/) (response)

## Related

- [All schemas](/api/schemas/)
- [`openapi.json`](/openapi.json), at `#/components/schemas/ChannelInviteLinkViewDto`
- [REST API overview](/api/)
