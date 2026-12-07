---
title: "CreateReplyRequestDto"
description: "Wire type CreateReplyRequestDto: its JSON fields, types and where the API uses it."
kind: schema
status: beta
since: "api v1"
source: generated
---

`CreateReplyRequestDto` is a JSON type in the BBA wire protocol, defined in the open-source `bba-proto` crate.

**Status:** beta · **Since:** api v1

## Fields

As sent by the client:

- `grounding` ([`GroundingKind`](/api/schemas/grounding-kind/), required)
- `markdown_body` (string, required)
- `protocol_version` (integer, optional, default `1`)
- `signature_b64` (string, required)
- `signature_suite` ([`CipherSuiteId`](/api/schemas/cipher-suite-id/), optional, default `"MlDsa87"`)

## Used by

- Request body of [`POST /v1/posts/{id}/replies`](/api/boards/create-reply/)

## Related

- [All schemas](/api/schemas/)
- [`openapi.json`](/openapi.json), at `#/components/schemas/CreateReplyRequestDto`
- [REST API overview](/api/)
