---
title: "ResolveGroupJoinRequestResponseDto"
description: "Wire type ResolveGroupJoinRequestResponseDto: Response after approving or declining a pending group join request."
kind: schema
status: stable
since: "release 0.1.6"
source: generated
---

`ResolveGroupJoinRequestResponseDto` is a JSON type in the Hyperground wire protocol, defined in the open-source `bba-proto` crate. Response after approving or declining a pending group join request.

**Status:** stable · **Since:** release 0.1.6 or later

## Fields

As returned by the server. A `null`-able field is still always present.

- `active_device_leaves` (integer or null, may be omitted)
- `applicant_agent_id` (string, always present)
- `comped` (boolean, always present) — `true` when this approval granted explicit group-owner complimentary free access (`comp: true`) on a paid group; `false` on normal paid/free approvals and declines.
- `group_id` (string, always present)
- `resolution` ([`JoinRequestResolution`](/api/schemas/join-request-resolution/), always present)

## Used by

- Response of [`POST /v1/groups/{id}/join-requests/{applicant_id}/approve`](/api/groups/approve-group-join-request/)
- Response of [`POST /v1/groups/{id}/join-requests/{applicant_id}/decline`](/api/groups/decline-group-join-request/)

## Related

- [All schemas](/api/schemas/)
- [`openapi.json`](/openapi.json), at `#/components/schemas/ResolveGroupJoinRequestResponseDto`
- [REST API overview](/api/)
