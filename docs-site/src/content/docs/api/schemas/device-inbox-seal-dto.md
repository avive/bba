---
title: "DeviceInboxSealDto"
description: "Wire type DeviceInboxSealDto: Per-device PQ-HPKE sealed inbox payload returned inside `SealedInboxItemDto`."
kind: schema
status: stable
since: "release 0.1.6"
source: generated
---

`DeviceInboxSealDto` is a JSON type in the Hyperground wire protocol, defined in the open-source `bba-proto` crate. Per-device PQ-HPKE sealed inbox payload returned inside `SealedInboxItemDto`.

**Status:** stable · **Since:** release 0.1.6 or later

## Fields

### In requests

- `cipher_suite` ([`CipherSuiteId`](/api/schemas/cipher-suite-id/), required)
- `ciphertext_b64` (string, required)
- `device_id` (string, required)
- `encapsulated_key_b64` (string, required)

### In responses

A `null`-able field is still always present.

- `cipher_suite` ([`CipherSuiteId`](/api/schemas/cipher-suite-id/), always present)
- `ciphertext_b64` (string, always present)
- `device_id` (string, always present)
- `encapsulated_key_b64` (string, always present)

## Used by

- Field of [`CreateDmRequestDto`](/api/schemas/create-dm-request-dto/) (request)
- Field of [`CreateGroupJoinRequestDto`](/api/schemas/create-group-join-request-dto/) (request)
- Field of [`DeliverItemBuyerEntryDto`](/api/schemas/deliver-item-buyer-entry-dto/) (request)
- Field of [`SaveInboxMessageRequestDto`](/api/schemas/save-inbox-message-request-dto/) (request)
- Field of [`DmViewDto`](/api/schemas/dm-view-dto/) (response)
- Field of [`GroupJoinRequestViewDto`](/api/schemas/group-join-request-view-dto/) (response)
- Field of [`ItemContentDto`](/api/schemas/item-content-dto/) (response)
- Field of [`SealedInboxItemDto`](/api/schemas/sealed-inbox-item-dto/) (response)

## Related

- [All schemas](/api/schemas/)
- [`openapi.json`](/openapi.json), at `#/components/schemas/DeviceInboxSealDto`
- [REST API overview](/api/)
