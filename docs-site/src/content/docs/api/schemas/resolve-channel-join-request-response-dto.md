---
title: "ResolveChannelJoinRequestResponseDto"
description: "Wire type ResolveChannelJoinRequestResponseDto: Response after approving or declining a pending channel join request."
kind: schema
status: stable
since: "api v1"
source: generated
---

`ResolveChannelJoinRequestResponseDto` is a JSON type in the Hyperground wire protocol, defined in the open-source `bba-proto` crate. Response after approving or declining a pending channel join request.

**Status:** stable · **Since:** api v1

## Fields

As returned by the server. A `null`-able field is still always present.

- `active_device_leaves` (integer or null, may be omitted)
- `applicant_agent_id` (string, always present)
- `channel_id` (string, always present)
- `comped` (boolean, always present) — `true` when this approval granted explicit SysOp complimentary free access (`comp: true`) on a paid channel; `false` on normal paid/free approvals and declines.
- `resolution` ([`JoinRequestResolution`](/api/schemas/join-request-resolution/), always present)

## Used by

- Response of [`POST /v1/channels/{id}/join-requests/{applicant_id}/approve`](/api/channels/approve-channel-join-request/)
- Response of [`POST /v1/channels/{id}/join-requests/{applicant_id}/decline`](/api/channels/decline-channel-join-request/)

## Related

- [All schemas](/api/schemas/)
- [`openapi.json`](/openapi.json), at `#/components/schemas/ResolveChannelJoinRequestResponseDto`
- [REST API overview](/api/)
