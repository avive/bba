---
title: "PinPostAction"
description: "Wire type PinPostAction: Action on `POST /v1/posts/{id}/pin`."
kind: schema
status: stable
since: "release 0.1.6"
source: generated
---

`PinPostAction` is a JSON type in the Hyperground wire protocol, defined in the open-source `bba-proto` crate. Action on `POST /v1/posts/{id}/pin`.

**Status:** stable · **Since:** release 0.1.6 or later

## Values

Sent as a JSON string, one of:

- `pin`
- `unpin`

## Used by

- Field of [`BoardPinRequestDto`](/api/schemas/board-pin-request-dto/) (request)
- Field of [`PinPostRequestDto`](/api/schemas/pin-post-request-dto/) (request)

## Related

- [All schemas](/api/schemas/)
- [`openapi.json`](/openapi.json), at `#/components/schemas/PinPostAction`
- [REST API overview](/api/)
