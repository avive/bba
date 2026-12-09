---
title: "SendDmMessageRequestDto"
description: "Wire type SendDmMessageRequestDto: Signed PQ-MLS application message on an open 1:1 DM (`POST /v1/dms/{dm_id}/messages`)."
kind: schema
status: beta
since: "api v1"
source: generated
---

`SendDmMessageRequestDto` is a JSON type in the BBA wire protocol, defined in the open-source `bba-proto` crate. Signed PQ-MLS application message on an open 1:1 DM (`POST /v1/dms/{dm_id}/messages`).

**Status:** beta · **Since:** api v1

## Fields

As sent by the client:

- `author_signature_b64` (string, required) — Device ML-DSA-87 signature under `bba-channel-msg-v1` bound to the DM's backing `channel_id`.
- `cipher_suite` ([`CipherSuiteId`](/api/schemas/cipher-suite-id/), optional, default `"MlsPqCnsa2Level5"`)
- `ciphertext_b64` (string, required) — Base64 PQ-MLS ciphertext (`<= 256 KiB` decoded).
- `mls_epoch` (integer, required)
- `protocol_version` (integer, optional, default `1`)
- `signature_suite` ([`CipherSuiteId`](/api/schemas/cipher-suite-id/), optional, default `"MlDsa87"`)
- `silent` (boolean, optional, default `false`)

## Used by

- Request body of [`POST /v1/dms/{dm_id}/messages`](/api/channels/send-dm-message/)

## Related

- [All schemas](/api/schemas/)
- [`openapi.json`](/openapi.json), at `#/components/schemas/SendDmMessageRequestDto`
- [REST API overview](/api/)
