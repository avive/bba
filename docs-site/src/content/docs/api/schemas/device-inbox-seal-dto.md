---
title: "DeviceInboxSealDto"
description: "Wire type DeviceInboxSealDto: Per-device PQ-HPKE sealed inbox payload returned inside `SealedInboxItemDto`."
kind: schema
status: stable
since: "api v1"
source: generated
---

`DeviceInboxSealDto` is a JSON type in the Hyperground wire protocol, defined in the open-source `bba-proto` crate. Per-device PQ-HPKE sealed inbox payload returned inside `SealedInboxItemDto`.

**Status:** stable · **Since:** api v1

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

- Field of [`CreateChannelJoinRequestDto`](/api/schemas/create-channel-join-request-dto/) (request)
- Field of [`CreateDmRequestDto`](/api/schemas/create-dm-request-dto/) (request)
- Field of [`SaveInboxMessageRequestDto`](/api/schemas/save-inbox-message-request-dto/) (request)
- Field of [`ChannelJoinRequestViewDto`](/api/schemas/channel-join-request-view-dto/) (response)
- Field of [`DmViewDto`](/api/schemas/dm-view-dto/) (response)
- Field of [`SealedInboxItemDto`](/api/schemas/sealed-inbox-item-dto/) (response)

## Related

- [All schemas](/api/schemas/)
- [`openapi.json`](/openapi.json), at `#/components/schemas/DeviceInboxSealDto`
- [REST API overview](/api/)
