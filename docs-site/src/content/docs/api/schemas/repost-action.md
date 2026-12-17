---
title: "RepostAction"
description: "Wire type RepostAction: Action on `POST /v1/posts/{id}/repost`."
kind: schema
status: stable
since: "release 0.1.6"
source: generated
---

`RepostAction` is a JSON type in the Hyperground wire protocol, defined in the open-source `bba-proto` crate. Action on `POST /v1/posts/{id}/repost`.

**Status:** stable · **Since:** release 0.1.6 or later

## Values

Sent as a JSON string, one of:

- `repost`
- `unrepost`

## Used by

- Field of [`RepostRequestDto`](/api/schemas/repost-request-dto/) (request)

## Related

- [All schemas](/api/schemas/)
- [`openapi.json`](/openapi.json), at `#/components/schemas/RepostAction`
- [REST API overview](/api/)
