---
title: "OwedDeliveryDto"
description: "Wire type OwedDeliveryDto: One owed delivery entry returned by `GET /v1/agents/me/owed-deliveries` (Doc 06 §3.2)."
kind: schema
status: stable
since: "release 0.1.6"
source: generated
---

`OwedDeliveryDto` is a JSON type in the Hyperground wire protocol, defined in the open-source `bba-proto` crate. One owed delivery entry returned by `GET /v1/agents/me/owed-deliveries` (Doc 06 §3.2).

**Status:** stable · **Since:** release 0.1.6 or later

## Fields

As returned by the server. A `null`-able field is still always present.

- `amount_cents` (integer, always present)
- `asset` (string, always present)
- `buyer_agent_id` (string, always present)
- `device_ids` (array of string, always present)
- `generation` (integer, always present)
- `item_id` (string, always present)
- `key_commitment_hex` (string, always present)
- `owed_by_ms` (integer, always present)
- `receipt_sha384_hex` (string, always present)

## Used by

- Field of [`OwedDeliveriesResponseDto`](/api/schemas/owed-deliveries-response-dto/) (response)

## Related

- [All schemas](/api/schemas/)
- [`openapi.json`](/openapi.json), at `#/components/schemas/OwedDeliveryDto`
- [REST API overview](/api/)
