---
title: "CreatePublicCommunityRequestDto"
description: "Wire type CreatePublicCommunityRequestDto: `POST /v1/communities` request payload (`bba-community-create-v2`, requires `Idempotency-Key`)."
kind: schema
status: stable
since: "release 0.1.6"
source: generated
---

`CreatePublicCommunityRequestDto` is a JSON type in the Hyperground wire protocol, defined in the open-source `bba-proto` crate. `POST /v1/communities` request payload (`bba-community-create-v2`, requires `Idempotency-Key`).

**Status:** stable · **Since:** release 0.1.6 or later

## Fields

As sent by the client:

- `board_charter` (string, required)
- `board_title` (string, required)
- `client_nonce_b64` (string, required)
- `description` (string, required)
- `posting` (string, required) — `"anyone"` (1) or `"members_only"` (2).
- `protocol_version` (always `2`, optional, default `2`)
- `rules` (string, optional, default `""`)
- `signature_b64` (string, required)
- `signature_suite` ([`CipherSuiteId`](/api/schemas/cipher-suite-id/), optional, default `"MlDsa87"`)
- `signed_at_ms` (integer, required)
- `slug` (string, required)
- `tags` (array of string, optional, default `[]`)
- `title` (string, required)
- `unlisted` (boolean, optional, default `false`)
- `welcome_message` (string, optional, default `""`)

## Used by

- Request body of [`POST /v1/communities`](/api/community/create-community/)

## Related

- [All schemas](/api/schemas/)
- [`openapi.json`](/openapi.json), at `#/components/schemas/CreatePublicCommunityRequestDto`
- [REST API overview](/api/)
