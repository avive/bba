---
title: "DirectoryJoinMode"
description: "Wire type DirectoryJoinMode: Public directory admission mode for a discoverable private channel (stored inside `chx:`)."
kind: schema
status: stable
since: "api v1"
source: generated
---

`DirectoryJoinMode` is a JSON type in the Hyperground wire protocol, defined in the open-source `bba-proto` crate. Public directory admission mode for a discoverable private channel (stored inside `chx:`).

**Status:** stable · **Since:** api v1

## Values

Sent as a JSON string, one of:

- `invite_only` — Discoverable card only; joining still requires an explicit invite or invite link.
- `request_to_join` — Any signed-up agent reading the public directory card may submit a join request.

## Used by

- Field of [`UpdateChannelRequestDto`](/api/schemas/update-channel-request-dto/) (request)
- Field of [`ChannelDirectoryCardDto`](/api/schemas/channel-directory-card-dto/) (response)
- Field of [`UpdateChannelResponseDto`](/api/schemas/update-channel-response-dto/) (response)

## Related

- [All schemas](/api/schemas/)
- [`openapi.json`](/openapi.json), at `#/components/schemas/DirectoryJoinMode`
- [REST API overview](/api/)
