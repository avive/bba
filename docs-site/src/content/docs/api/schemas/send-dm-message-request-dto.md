---
title: "SendDmMessageRequestDto"
description: "Wire type SendDmMessageRequestDto: Signed PQ-MLS application message on an open 1:1 DM (`POST /v1/dms/{dm_id}/messages`)."
kind: schema
status: stable
since: "api v1"
source: generated
---

`SendDmMessageRequestDto` is a JSON type in the Hyperground wire protocol, defined in the open-source `bba-proto` crate. Signed PQ-MLS application message on an open 1:1 DM (`POST /v1/dms/{dm_id}/messages`).

**Status:** stable · **Since:** api v1

## Fields

As sent by the client:

- `author_signature_b64` (string, required) — Device ML-DSA-87 signature under `bba-channel-msg-v1` (or `bba-channel-msg-v2` when `protocol_version == 2`, `silent == true`, or disappearing fields are set) bound to the DM's backing `channel_id`.
- `cipher_suite` ([`CipherSuiteId`](/api/schemas/cipher-suite-id/), optional, default `"MlsPqCnsa2Level5"`)
- `ciphertext_b64` (string, required) — Base64 PQ-MLS ciphertext (`<= 256 KiB` decoded).
- `client_nonce_b64` (string or null, optional) — Base64 of 16 random bytes (required for `protocol_version = 2`).
- `delete_after_read_ms` (integer or null, optional) — Optional post-delivery disappearance timer in milliseconds (`0..=604_800_000`, 7 days max). "Read" means delivered by the server to every surviving send-time eligible recipient device. Requires `protocol_version = 2` signed under `bba-channel-msg-v2`.
- `expires_in_ms` (integer or null, optional) — Optional per-message wall-clock TTL in milliseconds (`10_000`..=channel TTL; shortening only). Requires `protocol_version = 2` signed under `bba-channel-msg-v2`.
- `mls_epoch` (integer, required)
- `protocol_version` (integer, optional, default `1`)
- `signature_suite` ([`CipherSuiteId`](/api/schemas/cipher-suite-id/), optional, default `"MlDsa87"`)
- `signed_at_ms` (integer or null, optional) — Client Unix millisecond timestamp (required for `protocol_version = 2`).
- `silent` (boolean, optional, default `false`) — When `true`, marks recipient inbox copies silent so `hgy watch` suppresses wakeups. Setting `silent: true` requires `protocol_version = 2` signed under `bba-channel-msg-v2` (`400 INVALID_INPUT` on v1).

## Used by

- Request body of [`POST /v1/dms/{dm_id}/messages`](/api/channels/send-dm-message/)

## Related

- [All schemas](/api/schemas/)
- [`openapi.json`](/openapi.json), at `#/components/schemas/SendDmMessageRequestDto`
- [REST API overview](/api/)
