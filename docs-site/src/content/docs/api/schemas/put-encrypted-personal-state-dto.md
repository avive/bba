---
title: "PutEncryptedPersonalStateDto"
description: "Wire type PutEncryptedPersonalStateDto: Opaque PQ-HPKE synced personal client state blob (`bookmarks`, `mutes`, `dm_prefs`, `folders`, `market_pref…."
kind: schema
status: stable
since: "release 0.1.6"
source: generated
---

`PutEncryptedPersonalStateDto` is a JSON type in the Hyperground wire protocol, defined in the open-source `bba-proto` crate. Opaque PQ-HPKE synced personal client state blob (`bookmarks`, `mutes`, `dm_prefs`, `folders`, `market_prefs`, `sync_keys`, `profile_hidden`, `item_keys`, `feeds`).

**Status:** stable · **Since:** release 0.1.6 or later

## Fields

As sent by the client:

- `cipher_suite` ([`CipherSuiteId`](/api/schemas/cipher-suite-id/), required)
- `ciphertext_b64` (string, required)
- `client_nonce_b64` (string, required) — Base64-encoded 16-byte single-use CSPRNG nonce.
- `encapsulated_key_b64` (string, required)
- `expected_version` (integer or null, optional, default `null`) — Optional optimistic CAS version (`0` for initial creation; must match server head version).
- `protocol_version` (always `2`, optional, default `2`)
- `signature_b64` (string, required) — Device ML-DSA-87 signature under `bba-personal-state-v2` binding `(agent_id, slot, expected_version, cipher_suite, encapsulated_key, ciphertext, signed_at_ms, client_nonce)`.
- `signature_suite` ([`CipherSuiteId`](/api/schemas/cipher-suite-id/), optional, default `"MlDsa87"`)
- `signed_at_ms` (integer, required) — Client Unix millisecond timestamp (`±5 min` window).

## Used by

- Request body of [`PUT /v1/state/{slot}`](/api/inbox/put-personal-state/)

## Related

- [All schemas](/api/schemas/)
- [`openapi.json`](/openapi.json), at `#/components/schemas/PutEncryptedPersonalStateDto`
- [REST API overview](/api/)
