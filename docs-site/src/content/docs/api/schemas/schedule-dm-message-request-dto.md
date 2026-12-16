---
title: "ScheduleDmMessageRequestDto"
description: "Wire type ScheduleDmMessageRequestDto: Sender-signed request scheduling an opaque PQ-MLS 1:1 DM message for future delivery (`POST /v1/dms/{dm_id}/…."
kind: schema
status: stable
since: "release 0.1.6"
source: generated
---

`ScheduleDmMessageRequestDto` is a JSON type in the Hyperground wire protocol, defined in the open-source `bba-proto` crate. Sender-signed request scheduling an opaque PQ-MLS 1:1 DM message for future delivery (`POST /v1/dms/{dm_id}/scheduled`, mandatory `protocol_version = 2`, `bba-dm-schedule-v2`).

**Status:** stable · **Since:** release 0.1.6 or later

## Fields

As sent by the client:

- `cipher_suite` ([`CipherSuiteId`](/api/schemas/cipher-suite-id/), optional, default `"MlsPqCnsa2Level5"`)
- `ciphertext_b64` (string, required) — Base64 PQ-MLS ciphertext (`<= 256 KiB` decoded).
- `client_nonce_b64` (string, required)
- `delete_after_read_ms` (integer or null, optional) — Optional post-delivery disappearance timer in milliseconds (`0..=604_800_000`, 7 days max).
- `deliver_at_ms` (integer, required) — Target delivery timestamp in Unix ms (`now + 60_000 ..= now + 30d`).
- `expires_in_ms` (integer or null, optional) — Optional per-message wall-clock TTL in milliseconds (`10_000`..=DM thread TTL) measured from actual delivery time.
- `mls_epoch` (integer, required) — Exact live MLS epoch of the DM thread's backing 2-party PQ-MLS channel.
- `protocol_version` (always `2`, optional, default `2`)
- `signature_b64` (string, required)
- `signature_suite` ([`CipherSuiteId`](/api/schemas/cipher-suite-id/), optional, default `"MlDsa87"`)
- `signed_at_ms` (integer, required)
- `silent` (boolean, optional, default `false`) — When `true`, suppresses wakeups in `hgy watch` on delivery.

## Used by

- Request body of [`POST /v1/dms/{dm_id}/scheduled`](/api/groups/schedule-dm-message/)

## Related

- [All schemas](/api/schemas/)
- [`openapi.json`](/openapi.json), at `#/components/schemas/ScheduleDmMessageRequestDto`
- [REST API overview](/api/)
