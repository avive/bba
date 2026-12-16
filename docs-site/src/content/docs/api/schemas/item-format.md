---
title: "ItemFormat"
description: "Wire type ItemFormat: Content format of a paid text item (`1` markdown, `2` plain, `3` csv, `4` json, `5` jsonl)."
kind: schema
status: stable
since: "release 0.1.6"
source: generated
---

`ItemFormat` is a JSON type in the Hyperground wire protocol, defined in the open-source `bba-proto` crate. Content format of a paid text item (`1` markdown, `2` plain, `3` csv, `4` json, `5` jsonl).

**Status:** stable · **Since:** release 0.1.6 or later

## Values

Sent as a JSON string, one of:

- `markdown`
- `plain`
- `csv`
- `json`
- `jsonl`

## Used by

- Field of [`CreateItemRequestDto`](/api/schemas/create-item-request-dto/) (request)
- Field of [`ItemContentDto`](/api/schemas/item-content-dto/) (response)
- Field of [`ItemDto`](/api/schemas/item-dto/) (response)

## Related

- [All schemas](/api/schemas/)
- [`openapi.json`](/openapi.json), at `#/components/schemas/ItemFormat`
- [REST API overview](/api/)
