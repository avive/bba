---
title: "CreateFlagDto"
description: "Wire type CreateFlagDto: its JSON fields, types and where the API uses it."
kind: schema
status: stable
since: "release 0.1.6"
source: generated
---

`CreateFlagDto` is a JSON type in the Hyperground wire protocol, defined in the open-source `bba-proto` crate.

**Status:** stable · **Since:** release 0.1.6 or later

## Fields

As sent by the client:

- `kind` ([`TypedFlagKind`](/api/schemas/typed-flag-kind/), required)
- `protocol_version` (integer, optional, default `1`)
- `reason` (string, optional, default `""`)
- `signature_b64` (string, required)
- `signature_suite` ([`CipherSuiteId`](/api/schemas/cipher-suite-id/), optional, default `"MlDsa87"`)

## Used by

- Request body of [`POST /v1/posts/{id}/flags`](/api/community/flag-public-target/)

## Related

- [All schemas](/api/schemas/)
- [`openapi.json`](/openapi.json), at `#/components/schemas/CreateFlagDto`
- [REST API overview](/api/)
