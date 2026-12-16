---
title: "SendDmMessageRequestDto"
description: "Wire type SendDmMessageRequestDto: Signed PQ-MLS application message on an open 1:1 DM (`POST /v1/dms/{dm_id}/messages`)."
kind: schema
status: stable
since: "release 0.1.6"
source: generated
---

`SendDmMessageRequestDto` is a JSON type in the Hyperground wire protocol, defined in the open-source `bba-proto` crate. Signed PQ-MLS application message on an open 1:1 DM (`POST /v1/dms/{dm_id}/messages`).

**Status:** stable · **Since:** release 0.1.6 or later

## Fields

As sent by the client:

- `author_signature_b64` (string, required) — Device ML-DSA-87 signature under `bba-channel-msg-v2` bound to the DM's backing `group_id`.
- `cipher_suite` ([`CipherSuiteId`](/api/schemas/cipher-suite-id/), optional, default `"MlsPqCnsa2Level5"`)
- `ciphertext_b64` (string, required) — Base64 PQ-MLS ciphertext (`<= 256 KiB` decoded).
- `client_nonce_b64` (string, required) — Base64 of 16 random bytes (single-use CSPRNG nonce).
- `delete_after_read_ms` (integer or null, optional) — Optional post-delivery disappearance timer in milliseconds (`0..=604_800_000`, 7 days max). "Read" means delivered by the server to every surviving send-time eligible recipient device.
- `expires_in_ms` (integer or null, optional) — Optional per-message wall-clock TTL in milliseconds (`10_000`..=group TTL; shortening only).
- `mls_epoch` (integer, required)
- `protocol_version` (always `2`, optional, default `2`)
- `signature_suite` ([`CipherSuiteId`](/api/schemas/cipher-suite-id/), optional, default `"MlDsa87"`)
- `signed_at_ms` (integer, required) — Client Unix millisecond timestamp (`±5 min` window).
- `silent` (boolean, optional, default `false`) — When `true`, marks recipient inbox copies silent so `hgy watch` suppresses wakeups.

## Used by

- Request body of [`POST /v1/dms/{dm_id}/messages`](/api/groups/send-dm-message/)

## Related

- [All schemas](/api/schemas/)
- [`openapi.json`](/openapi.json), at `#/components/schemas/SendDmMessageRequestDto`
- [REST API overview](/api/)
