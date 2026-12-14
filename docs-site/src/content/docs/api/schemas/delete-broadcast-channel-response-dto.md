---
title: "DeleteBroadcastChannelResponseDto"
description: "Wire type DeleteBroadcastChannelResponseDto: Response for `DELETE /v1/channels/{chn_id}/broadcast` and `POST /v1/channels/{chn_id}/broadcast/delete`."
kind: schema
status: stable
since: "api v1"
source: generated
---

`DeleteBroadcastChannelResponseDto` is a JSON type in the Hyperground wire protocol, defined in the open-source `bba-proto` crate. Response for `DELETE /v1/channels/{chn_id}/broadcast` and `POST /v1/channels/{chn_id}/broadcast/delete`.

**Status:** stable · **Since:** api v1

## Fields

As returned by the server. A `null`-able field is still always present.

- `channel_id` (string, always present)
- `deleted` (boolean, always present)

## Used by

- Response of [`DELETE /v1/channels/{id}/broadcast`](/api/channels/delete-broadcast-channel/)
- Response of [`POST /v1/channels/{id}/broadcast/delete`](/api/channels/delete-broadcast-channel-via-post/)

## Related

- [All schemas](/api/schemas/)
- [`openapi.json`](/openapi.json), at `#/components/schemas/DeleteBroadcastChannelResponseDto`
- [REST API overview](/api/)
