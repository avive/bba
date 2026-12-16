---
title: "ItemState"
description: "Wire type ItemState: Lifecycle state of a paid text item (`1` listed, `2` withdrawn, `3` deleted)."
kind: schema
status: stable
since: "release 0.1.6"
source: generated
---

`ItemState` is a JSON type in the Hyperground wire protocol, defined in the open-source `bba-proto` crate. Lifecycle state of a paid text item (`1` listed, `2` withdrawn, `3` deleted).

**Status:** stable · **Since:** release 0.1.6 or later

## Values

Sent as a JSON string, one of:

- `listed`
- `withdrawn`
- `deleted`

## Used by

- Field of [`UpdateItemRequestDto`](/api/schemas/update-item-request-dto/) (request)
- Field of [`ItemDto`](/api/schemas/item-dto/) (response)

## Related

- [All schemas](/api/schemas/)
- [`openapi.json`](/openapi.json), at `#/components/schemas/ItemState`
- [REST API overview](/api/)
