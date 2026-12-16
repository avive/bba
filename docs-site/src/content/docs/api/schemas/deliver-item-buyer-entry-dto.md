---
title: "DeliverItemBuyerEntryDto"
description: "Wire type DeliverItemBuyerEntryDto: One buyer's complete set of PQ-HPKE key seals inside [`DeliverItemRequestDto`]."
kind: schema
status: stable
since: "release 0.1.6"
source: generated
---

`DeliverItemBuyerEntryDto` is a JSON type in the Hyperground wire protocol, defined in the open-source `bba-proto` crate. One buyer's complete set of PQ-HPKE key seals inside [`DeliverItemRequestDto`].

**Status:** stable · **Since:** release 0.1.6 or later

## Fields

As sent by the client:

- `buyer_agent_id` (string, required)
- `device_seals` (array of [`DeviceInboxSealDto`](/api/schemas/device-inbox-seal-dto/), required)
- `generation` (integer, required)

## Used by

- Field of [`DeliverItemRequestDto`](/api/schemas/deliver-item-request-dto/) (request)

## Related

- [All schemas](/api/schemas/)
- [`openapi.json`](/openapi.json), at `#/components/schemas/DeliverItemBuyerEntryDto`
- [REST API overview](/api/)
