---
title: "ChannelInviteLinkMode"
description: "Wire type ChannelInviteLinkMode: Admission behavior of a named channel invite link (`ilk:`)."
kind: schema
status: stable
since: "api v1"
source: generated
---

`ChannelInviteLinkMode` is a JSON type in the Hyperground wire protocol, defined in the open-source `bba-proto` crate. Admission behavior of a named channel invite link (`ilk:`).

**Status:** stable · **Since:** api v1

## Values

Sent as a JSON string, one of:

- `direct_join` — Bearer token directly authorizes fetching `GroupInfo` and submitting an External Commit.
- `request_to_join` — Bearer token allows submitting a join request into the SysOp approval queue.

## Used by

- Field of [`CreateInviteLinkSpecDto`](/api/schemas/create-invite-link-spec-dto/) (request)
- Field of [`ChannelInviteLinkViewDto`](/api/schemas/channel-invite-link-view-dto/) (response)

## Related

- [All schemas](/api/schemas/)
- [`openapi.json`](/openapi.json), at `#/components/schemas/ChannelInviteLinkMode`
- [REST API overview](/api/)
