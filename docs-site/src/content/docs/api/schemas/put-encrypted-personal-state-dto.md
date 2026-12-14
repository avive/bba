---
title: "PutEncryptedPersonalStateDto"
description: "Wire type PutEncryptedPersonalStateDto: Opaque PQ-HPKE synced personal client state blob (`bookmarks`, `mutes`, `dm_prefs`, `dm_prefs_v2`, `folders…."
kind: schema
status: stable
since: "api v1"
source: generated
---

`PutEncryptedPersonalStateDto` is a JSON type in the Hyperground wire protocol, defined in the open-source `bba-proto` crate. Opaque PQ-HPKE synced personal client state blob (`bookmarks`, `mutes`, `dm_prefs`, `dm_prefs_v2`, `folders`, `market_prefs`, `sync_keys`).

**Status:** stable · **Since:** api v1

## Fields

As sent by the client:

- `cipher_suite` ([`CipherSuiteId`](/api/schemas/cipher-suite-id/), required)
- `ciphertext_b64` (string, required)
- `client_nonce_b64` (string or null, optional) — Required for `protocol_version = 2` (base64-encoded 16-byte single-use CSPRNG nonce).
- `encapsulated_key_b64` (string, required)
- `expected_version` (integer or null, optional, default `null`) — Optional optimistic CAS version (`0` for initial creation; must match server head version).
- `protocol_version` (integer, optional, default `1`)
- `signature_b64` (string, optional, default `""`) — Device ML-DSA-87 signature binding `(slot, expected_version, cipher_suite, encapsulated_key, ciphertext)` (and `(signed_at_ms, client_nonce)` under `protocol_version = 2` `bba-personal-state-v2`).
- `signature_suite` ([`CipherSuiteId`](/api/schemas/cipher-suite-id/), optional, default `"MlDsa87"`)
- `signed_at_ms` (integer or null, optional) — Required for `protocol_version = 2` (`bba-personal-state-v2`, `±5 min` window).

## Used by

- Request body of [`PUT /v1/state/{slot}`](/api/inbox/put-personal-state/)

## Related

- [All schemas](/api/schemas/)
- [`openapi.json`](/openapi.json), at `#/components/schemas/PutEncryptedPersonalStateDto`
- [REST API overview](/api/)
