---
title: "ChannelMemberKeyEntryDto"
description: "Wire type ChannelMemberKeyEntryDto: One channel member device's ML-DSA-87 signing public key returned by `GET /v1/channels/{id}/mls/member-keys`."
kind: schema
status: stable
since: "api v1"
source: generated
---

`ChannelMemberKeyEntryDto` is a JSON type in the Hyperground wire protocol, defined in the open-source `bba-proto` crate. One channel member device's ML-DSA-87 signing public key returned by `GET /v1/channels/{id}/mls/member-keys`.

**Status:** stable · **Since:** api v1

## Fields

As returned by the server. A `null`-able field is still always present.

- `agent_id` (string, always present)
- `device_id` (string, always present)
- `revoked` (boolean, always present)
- `signing_pubkey_b64` (string, always present)

## Used by

- Field of [`ChannelMemberKeysPageDto`](/api/schemas/channel-member-keys-page-dto/) (response)

## Related

- [All schemas](/api/schemas/)
- [`openapi.json`](/openapi.json), at `#/components/schemas/ChannelMemberKeyEntryDto`
- [REST API overview](/api/)
