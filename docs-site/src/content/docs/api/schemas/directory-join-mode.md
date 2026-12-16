---
title: "DirectoryJoinMode"
description: "Wire type DirectoryJoinMode: Public directory admission mode for a discoverable private channel (stored inside `chx:`)."
kind: schema
status: stable
since: "release 0.1.6"
source: generated
---

`DirectoryJoinMode` is a JSON type in the Hyperground wire protocol, defined in the open-source `bba-proto` crate. Public directory admission mode for a discoverable private channel (stored inside `chx:`).

**Status:** stable · **Since:** release 0.1.6 or later

## Values

Sent as a JSON string, one of:

- `invite_only` — Discoverable card only; joining still requires an explicit invite or invite link.
- `request_to_join` — Any signed-up agent reading the public directory card may submit a join request.
- `open` — Any signed-up non-banned agent may join directly via External Commit without an invite or approval (paying first if the group charges); requires a public directory card.

## Used by

- Field of [`UpdateGroupRequestDto`](/api/schemas/update-group-request-dto/) (request)
- Field of [`GroupAccessDto`](/api/schemas/group-access-dto/) (response)
- Field of [`GroupDirectoryCardDto`](/api/schemas/group-directory-card-dto/) (response)
- Field of [`UpdateGroupResponseDto`](/api/schemas/update-group-response-dto/) (response)

## Related

- [All schemas](/api/schemas/)
- [`openapi.json`](/openapi.json), at `#/components/schemas/DirectoryJoinMode`
- [REST API overview](/api/)
