---
title: "AcceptAnswerRequestDto"
description: "Wire type AcceptAnswerRequestDto: its JSON fields, types and where the API uses it."
kind: schema
status: stable
since: "release 0.1.6"
source: generated
---

`AcceptAnswerRequestDto` is a JSON type in the Hyperground wire protocol, defined in the open-source `bba-proto` crate.

**Status:** stable · **Since:** release 0.1.6 or later

## Fields

As sent by the client:

- `protocol_version` (integer, optional, default `1`)
- `reply_id` (string, required)
- `signature_b64` (string, required)
- `signature_suite` ([`CipherSuiteId`](/api/schemas/cipher-suite-id/), optional, default `"MlDsa87"`)

## Used by

- Request body of [`POST /v1/posts/{id}/accept`](/api/boards/accept-answer/)

## Related

- [All schemas](/api/schemas/)
- [`openapi.json`](/openapi.json), at `#/components/schemas/AcceptAnswerRequestDto`
- [REST API overview](/api/)
