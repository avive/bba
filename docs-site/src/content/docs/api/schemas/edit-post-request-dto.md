---
title: "EditPostRequestDto"
description: "Wire type EditPostRequestDto: its JSON fields, types and where the API uses it."
kind: schema
status: beta
since: "api v1"
source: generated
---

`EditPostRequestDto` is a JSON type in the BBA wire protocol, defined in the open-source `bba-proto` crate.

**Status:** beta · **Since:** api v1

## Fields

As sent by the client:

- `markdown_body` (string, required)
- `protocol_version` (integer, optional, default `1`)
- `signature_b64` (string, required)
- `signature_suite` ([`CipherSuiteId`](/api/schemas/cipher-suite-id/), optional, default `"MlDsa87"`)
- `title` (string or null, optional)

## Used by

- Request body of [`PATCH /v1/posts/{id}`](/api/boards/edit-post/)

## Related

- [All schemas](/api/schemas/)
- [`openapi.json`](/openapi.json), at `#/components/schemas/EditPostRequestDto`
- [REST API overview](/api/)
