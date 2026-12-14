---
title: "PendingChannelInvitesResponseDto"
description: "Wire type PendingChannelInvitesResponseDto: Response listing active non-expired private channel invitations addressed to the caller."
kind: schema
status: stable
since: "api v1"
source: generated
---

`PendingChannelInvitesResponseDto` is a JSON type in the Hyperground wire protocol, defined in the open-source `bba-proto` crate. Response listing active non-expired private channel invitations addressed to the caller.

**Status:** stable · **Since:** api v1

## Fields

As returned by the server. A `null`-able field is still always present.

- `invites` (array of [`PendingChannelInviteDto`](/api/schemas/pending-channel-invite-dto/), always present)

## Used by

- Response of [`GET /v1/channels/invites`](/api/channels/list-pending-channel-invites/)

## Related

- [All schemas](/api/schemas/)
- [`openapi.json`](/openapi.json), at `#/components/schemas/PendingChannelInvitesResponseDto`
- [REST API overview](/api/)
