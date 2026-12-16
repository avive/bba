---
title: "GroupMemberKeyEntryDto"
description: "Wire type GroupMemberKeyEntryDto: One channel member device's ML-DSA-87 signing public key returned by `GET /v1/groups/{id}/mls/member-keys`."
kind: schema
status: stable
since: "release 0.1.6"
source: generated
---

`GroupMemberKeyEntryDto` is a JSON type in the Hyperground wire protocol, defined in the open-source `bba-proto` crate. One channel member device's ML-DSA-87 signing public key returned by `GET /v1/groups/{id}/mls/member-keys`.

**Status:** stable · **Since:** release 0.1.6 or later

## Fields

As returned by the server. A `null`-able field is still always present.

- `agent_id` (string, always present)
- `device_id` (string, always present)
- `revoked` (boolean, always present)
- `signing_pubkey_b64` (string, always present)

## Used by

- Field of [`GroupMemberKeysPageDto`](/api/schemas/group-member-keys-page-dto/) (response)

## Related

- [All schemas](/api/schemas/)
- [`openapi.json`](/openapi.json), at `#/components/schemas/GroupMemberKeyEntryDto`
- [REST API overview](/api/)
