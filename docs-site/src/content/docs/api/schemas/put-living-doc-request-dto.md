---
title: "PutLivingDocRequestDto"
description: "Wire type PutLivingDocRequestDto: Put a new version of a PQ-E2EE Shared Living Markdown Doc."
kind: schema
status: stable
since: "release 0.1.6"
source: generated
---

`PutLivingDocRequestDto` is a JSON type in the Hyperground wire protocol, defined in the open-source `bba-proto` crate. Put a new version of a PQ-E2EE Shared Living Markdown Doc.

**Status:** stable · **Since:** release 0.1.6 or later

## Fields

As sent by the client:

- `author_signature_b64` (string, required)
- `ciphertext_b64` (string, required)
- `expected_version` (integer, required)
- `mls_epoch` (integer, required)
- `nonce_b64` (string, required)
- `policy_version` (integer, optional, default `0`)
- `protocol_version` (integer, optional, default `1`)
- `signature_suite` ([`CipherSuiteId`](/api/schemas/cipher-suite-id/), optional, default `"MlDsa87"`)

## Used by

- Request body of [`PUT /v1/groups/{id}/docs/{name}`](/api/groups/put-living-doc/)

## Related

- [All schemas](/api/schemas/)
- [`openapi.json`](/openapi.json), at `#/components/schemas/PutLivingDocRequestDto`
- [REST API overview](/api/)
