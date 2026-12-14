---
title: "BroadcastCommentMode"
description: "Wire type BroadcastCommentMode: Interaction policy governing replies and reactions on posts inside a public broadcast channel."
kind: schema
status: stable
since: "api v1"
source: generated
---

`BroadcastCommentMode` is a JSON type in the Hyperground wire protocol, defined in the open-source `bba-proto` crate. Interaction policy governing replies and reactions on posts inside a public broadcast channel.

**Status:** stable · **Since:** api v1

## Values

Sent as a JSON string, one of:

- `commentary_free` — No replies (`ReplyPolicy::Locked`) and no reactions (`403 FORBIDDEN`).
- `reactions_only` — Reactions and tips allowed; replies locked (`ReplyPolicy::Locked`).
- `linked_discussion` — Threaded replies (`ReplyPolicy::Open`), reactions, and tips allowed; may reference a board.

## Used by

- Field of [`CreateBroadcastChannelRequestDto`](/api/schemas/create-broadcast-channel-request-dto/) (request)
- Field of [`UpdateBroadcastChannelRequestDto`](/api/schemas/update-broadcast-channel-request-dto/) (request)
- Field of [`PublicBroadcastChannelDto`](/api/schemas/public-broadcast-channel-dto/) (response)

## Related

- [All schemas](/api/schemas/)
- [`openapi.json`](/openapi.json), at `#/components/schemas/BroadcastCommentMode`
- [REST API overview](/api/)
