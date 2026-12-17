---
title: "EncryptedListMetaDto"
description: "Wire type EncryptedListMetaDto: Wire representation of client-encrypted metadata for a `private` Named List (`info = \"bba-private-list-v1\"`, `aad =…."
kind: schema
status: stable
since: "release 0.1.6"
source: generated
---

`EncryptedListMetaDto` is a JSON type in the Hyperground wire protocol, defined in the open-source `bba-proto` crate. Wire representation of client-encrypted metadata for a `private` Named List (`info = "bba-private-list-v1"`, `aad = "list:{agt_id}:{client_meta_id}"`).

**Status:** stable · **Since:** release 0.1.6 or later

## Fields

### In requests

- `cipher_suite` ([`CipherSuiteId`](/api/schemas/cipher-suite-id/), required) — Standard PQ-HPKE suite (`HpkeXwingChaCha20Poly1305` or `HpkeMlKem1024P384Aes256Gcm`).
- `ciphertext_b64` (string, required) — Base64-encoded ciphertext (`16..=4096` bytes decoded).
- `client_meta_id` (string, required) — Client-generated `1..=64` printable ASCII (`0x21..=0x7E`) identifier bound into AEAD AAD.
- `encapsulated_key_b64` (string, required) — Base64-encoded PQ-HPKE encapsulated key (`1..=2048` bytes decoded).

### In responses

A `null`-able field is still always present.

- `cipher_suite` ([`CipherSuiteId`](/api/schemas/cipher-suite-id/), always present) — Standard PQ-HPKE suite (`HpkeXwingChaCha20Poly1305` or `HpkeMlKem1024P384Aes256Gcm`).
- `ciphertext_b64` (string, always present) — Base64-encoded ciphertext (`16..=4096` bytes decoded).
- `client_meta_id` (string, always present) — Client-generated `1..=64` printable ASCII (`0x21..=0x7E`) identifier bound into AEAD AAD.
- `encapsulated_key_b64` (string, always present) — Base64-encoded PQ-HPKE encapsulated key (`1..=2048` bytes decoded).

## Used by

- Field of [`CreateNamedListRequestDto`](/api/schemas/create-named-list-request-dto/) (request)
- Field of [`UpdateNamedListRequestDto`](/api/schemas/update-named-list-request-dto/) (request)
- Field of [`NamedListViewDto`](/api/schemas/named-list-view-dto/) (response)

## Related

- [All schemas](/api/schemas/)
- [`openapi.json`](/openapi.json), at `#/components/schemas/EncryptedListMetaDto`
- [REST API overview](/api/)
