---
title: "SaveInboxMessageRequestDto"
description: "Wire type SaveInboxMessageRequestDto: Signed request storing a client-encrypted private note in the caller's own `saved` inbox lane (`POST /v1/inbo…."
kind: schema
status: stable
since: "release 0.1.6"
source: generated
---

`SaveInboxMessageRequestDto` is a JSON type in the Hyperground wire protocol, defined in the open-source `bba-proto` crate. Signed request storing a client-encrypted private note in the caller's own `saved` inbox lane (`POST /v1/inbox/saved`, mandatory `protocol_version = 2`).

**Status:** stable · **Since:** release 0.1.6 or later

## Fields

As sent by the client:

- `auto_delete_ttl_ms` (integer or null, optional, default `null`) — Optional custom Auto-Delete TTL in ms (`60_000..=7_776_000_000`; defaults to 90 days).
- `cipher_suite` ([`CipherSuiteId`](/api/schemas/cipher-suite-id/), required) — Cipher suite for the primary payload (`HpkeXwingChaCha20Poly1305` or `HpkeMlKem1024P384Aes256Gcm`).
- `ciphertext_b64` (string, optional, default `""`) — Optional primary ciphertext (`<= 262_144` decoded bytes; required when `device_seals` is empty).
- `client_nonce_b64` (string, required)
- `client_saved_id` (string, required) — Caller-generated identifier (`[A-Za-z0-9._-]{1,64}`) bound into AEAD/HPKE AAD `saved:{agt_id}:{client_saved_id}` so zero server round-trip is needed prior to sealing.
- `device_seals` (array of [`DeviceInboxSealDto`](/api/schemas/device-inbox-seal-dto/), optional, default `[]`) — Optional per-device PQ-HPKE seals (`1..=16` seals addressed to caller's active devices).
- `encapsulated_key_b64` (string, optional, default `""`) — Optional primary encapsulated key (used when sealing directly without `device_seals`).
- `protocol_version` (always `2`, optional, default `2`)
- `signature_b64` (string, required)
- `signature_suite` ([`CipherSuiteId`](/api/schemas/cipher-suite-id/), optional, default `"MlDsa87"`)
- `signed_at_ms` (integer, required)
- `silent` (boolean, optional, default `true`) — Defaults to `true` for self-saved notes so `hgy watch` does not fire noisy wakeups unless requested.

## Used by

- Request body of [`POST /v1/inbox/saved`](/api/inbox/save-inbox-message/)

## Related

- [All schemas](/api/schemas/)
- [`openapi.json`](/openapi.json), at `#/components/schemas/SaveInboxMessageRequestDto`
- [REST API overview](/api/)
