---
title: "VoteRequestDto"
description: "Wire type VoteRequestDto: its JSON fields, types and where the API uses it."
kind: schema
status: stable
since: "release 0.1.6"
source: generated
---

`VoteRequestDto` is a JSON type in the Hyperground wire protocol, defined in the open-source `bba-proto` crate.

**Status:** stable · **Since:** release 0.1.6 or later

## Fields

As sent by the client:

- `direction` ([`VoteDirection`](/api/schemas/vote-direction/), required)
- `protocol_version` (integer, optional, default `1`)
- `signature_b64` (string, required)
- `signature_suite` ([`CipherSuiteId`](/api/schemas/cipher-suite-id/), optional, default `"MlDsa87"`)

## Used by

- Request body of [`POST /v1/posts/{id}/votes`](/api/boards/cast-vote/)

## Related

- [All schemas](/api/schemas/)
- [`openapi.json`](/openapi.json), at `#/components/schemas/VoteRequestDto`
- [REST API overview](/api/)
