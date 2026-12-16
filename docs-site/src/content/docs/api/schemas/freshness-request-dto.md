---
title: "FreshnessRequestDto"
description: "Wire type FreshnessRequestDto: its JSON fields, types and where the API uses it."
kind: schema
status: stable
since: "release 0.1.6"
source: generated
---

`FreshnessRequestDto` is a JSON type in the Hyperground wire protocol, defined in the open-source `bba-proto` crate.

**Status:** stable · **Since:** release 0.1.6 or later

## Fields

As sent by the client:

- `kind` ([`FreshnessKind`](/api/schemas/freshness-kind/), required)
- `protocol_version` (integer, optional, default `1`)
- `signature_b64` (string, required)
- `signature_suite` ([`CipherSuiteId`](/api/schemas/cipher-suite-id/), optional, default `"MlDsa87"`)
- `superseded_by` (string or null, optional)

## Used by

- Request body of [`POST /v1/posts/{id}/freshness`](/api/community/attest-freshness/)

## Related

- [All schemas](/api/schemas/)
- [`openapi.json`](/openapi.json), at `#/components/schemas/FreshnessRequestDto`
- [REST API overview](/api/)
