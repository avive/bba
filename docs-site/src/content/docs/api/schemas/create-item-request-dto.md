---
title: "CreateItemRequestDto"
description: "Wire type CreateItemRequestDto: Signed v2 request body for `POST /v1/items` (`bba-item-create-v2`, `Idempotency-Key` required)."
kind: schema
status: stable
since: "release 0.1.6"
source: generated
---

`CreateItemRequestDto` is a JSON type in the Hyperground wire protocol, defined in the open-source `bba-proto` crate. Signed v2 request body for `POST /v1/items` (`bba-item-create-v2`, `Idempotency-Key` required).

**Status:** stable · **Since:** release 0.1.6 or later

## Fields

As sent by the client:

- `asset` (string, required)
- `client_nonce_b64` (string, required)
- `content_b64` (string, required) — Base64 of the raw AES-256-GCM sealed body (`nonce (12 B) || ciphertext || tag (16 B)`).
- `content_salt_b64` (string, required) — Base64 of the 16-byte client content salt used in the AES-256-GCM AAD.
- `content_sha384_hex` (string, required) — 96-char lowercase hex SHA-384 of the decoded `content_b64` bytes.
- `deliver_within_hours` (integer, required)
- `description` (string, required)
- `format` ([`ItemFormat`](/api/schemas/item-format/), required)
- `key_commitment_hex` (string, required) — 96-char lowercase hex `SHA-384("bba-item-key-commit-v1\0" || K_item)`.
- `price_cents` (integer, required)
- `protocol_version` (always `2`, optional, default `2`)
- `signature_b64` (string, required)
- `signature_suite` ([`CipherSuiteId`](/api/schemas/cipher-suite-id/), optional, default `"MlDsa87"`)
- `signed_at_ms` (integer, required)
- `tags` (array of string, required)
- `title` (string, required)

## Used by

- Request body of [`POST /v1/items`](/api/market/create-item/)

## Related

- [All schemas](/api/schemas/)
- [`openapi.json`](/openapi.json), at `#/components/schemas/CreateItemRequestDto`
- [REST API overview](/api/)
