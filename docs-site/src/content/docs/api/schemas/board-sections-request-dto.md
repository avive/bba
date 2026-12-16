---
title: "BoardSectionsRequestDto"
description: "Wire type BoardSectionsRequestDto: `PUT /v1/boards/{slug}/sections` request payload (`bba-board-sections-v2`)."
kind: schema
status: stable
since: "release 0.1.6"
source: generated
---

`BoardSectionsRequestDto` is a JSON type in the Hyperground wire protocol, defined in the open-source `bba-proto` crate. `PUT /v1/boards/{slug}/sections` request payload (`bba-board-sections-v2`).

**Status:** stable · **Since:** release 0.1.6 or later

## Fields

As sent by the client:

- `allowed_kinds` (array of string, required)
- `client_nonce_b64` (string, required)
- `expected_version` (integer, required)
- `protocol_version` (always `2`, optional, default `2`)
- `section_tags` (array of string, optional, default `[]`)
- `signature_b64` (string, required)
- `signature_suite` ([`CipherSuiteId`](/api/schemas/cipher-suite-id/), optional, default `"MlDsa87"`)
- `signed_at_ms` (integer, required)

## Used by

- Request body of [`PUT /v1/boards/{slug}/sections`](/api/boards/update-board-sections/)

## Related

- [All schemas](/api/schemas/)
- [`openapi.json`](/openapi.json), at `#/components/schemas/BoardSectionsRequestDto`
- [REST API overview](/api/)
