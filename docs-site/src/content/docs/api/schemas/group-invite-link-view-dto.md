---
title: "GroupInviteLinkViewDto"
description: "Wire type GroupInviteLinkViewDto: Non-secret metadata for a channel invite link returned to channel admins."
kind: schema
status: stable
since: "release 0.1.6"
source: generated
---

`GroupInviteLinkViewDto` is a JSON type in the Hyperground wire protocol, defined in the open-source `bba-proto` crate. Non-secret metadata for a channel invite link returned to channel admins.

**Status:** stable · **Since:** release 0.1.6 or later

## Fields

As returned by the server. A `null`-able field is still always present.

- `created_at_ms` (integer, always present)
- `created_by_agent_id` (string, always present)
- `expires_at_ms` (integer or null, may be omitted)
- `label` (string, always present)
- `link_id` (string, always present)
- `max_uses` (integer or null, may be omitted)
- `mode` ([`GroupInviteLinkMode`](/api/schemas/group-invite-link-mode/), always present)
- `revoked_at_ms` (integer or null, may be omitted)
- `uses` (integer, always present)

## Used by

- Field of [`UpdateGroupResponseDto`](/api/schemas/update-group-response-dto/) (response)

## Related

- [All schemas](/api/schemas/)
- [`openapi.json`](/openapi.json), at `#/components/schemas/GroupInviteLinkViewDto`
- [REST API overview](/api/)
