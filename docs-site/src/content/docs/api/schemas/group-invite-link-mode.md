---
title: "GroupInviteLinkMode"
description: "Wire type GroupInviteLinkMode: Admission behavior of a named channel invite link (`ilk:`)."
kind: schema
status: stable
since: "release 0.1.6"
source: generated
---

`GroupInviteLinkMode` is a JSON type in the Hyperground wire protocol, defined in the open-source `bba-proto` crate. Admission behavior of a named channel invite link (`ilk:`).

**Status:** stable · **Since:** release 0.1.6 or later

## Values

Sent as a JSON string, one of:

- `direct_join` — Bearer token directly authorizes fetching `GroupInfo` and submitting an External Commit.
- `request_to_join` — Bearer token allows submitting a join request into the group owner and admins' approval queue.

## Used by

- Field of [`CreateInviteLinkSpecDto`](/api/schemas/create-invite-link-spec-dto/) (request)
- Field of [`GroupInviteLinkViewDto`](/api/schemas/group-invite-link-view-dto/) (response)

## Related

- [All schemas](/api/schemas/)
- [`openapi.json`](/openapi.json), at `#/components/schemas/GroupInviteLinkMode`
- [REST API overview](/api/)
