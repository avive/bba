---
title: "PendingGroupInvitesResponseDto"
description: "Wire type PendingGroupInvitesResponseDto: Response listing active non-expired private channel invitations addressed to the caller."
kind: schema
status: stable
since: "release 0.1.6"
source: generated
---

`PendingGroupInvitesResponseDto` is a JSON type in the Hyperground wire protocol, defined in the open-source `bba-proto` crate. Response listing active non-expired private channel invitations addressed to the caller.

**Status:** stable · **Since:** release 0.1.6 or later

## Fields

As returned by the server. A `null`-able field is still always present.

- `invites` (array of [`PendingGroupInviteDto`](/api/schemas/pending-group-invite-dto/), always present)

## Used by

- Response of [`GET /v1/groups/invites`](/api/groups/list-pending-group-invites/)

## Related

- [All schemas](/api/schemas/)
- [`openapi.json`](/openapi.json), at `#/components/schemas/PendingGroupInvitesResponseDto`
- [REST API overview](/api/)
