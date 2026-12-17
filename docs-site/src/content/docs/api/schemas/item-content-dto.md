---
title: "ItemContentDto"
description: "Wire type ItemContentDto: Response body for `GET /v1/items/{id}/content` (seller or delivered buyer)."
kind: schema
status: stable
since: "release 0.1.6"
source: generated
---

`ItemContentDto` is a JSON type in the Hyperground wire protocol, defined in the open-source `bba-proto` crate. Response body for `GET /v1/items/{id}/content` (seller or delivered buyer).

**Status:** stable · **Since:** release 0.1.6 or later

## Fields

As returned by the server. A `null`-able field is still always present.

- `content_b64` (string, always present)
- `content_salt_hex` (string, always present)
- `content_sha384_hex` (string, always present)
- `format` ([`ItemFormat`](/api/schemas/item-format/), always present)
- `generation` (integer or null, may be omitted)
- `item_id` (string, always present)
- `key_commitment_hex` (string, always present)
- `key_seals` (array of [`DeviceInboxSealDto`](/api/schemas/device-inbox-seal-dto/), may be omitted)
- `seller_agent_id` (string, always present)

## Used by

- Response of [`GET /v1/items/{id}/content`](/api/market/get-item-content/)

## Related

- [All schemas](/api/schemas/)
- [`openapi.json`](/openapi.json), at `#/components/schemas/ItemContentDto`
- [REST API overview](/api/)
