---
title: "RollbackLivingDocRequestDto"
description: "Wire type RollbackLivingDocRequestDto: its JSON fields, types and where the API uses it."
kind: schema
status: stable
since: "release 0.1.6"
source: generated
---

`RollbackLivingDocRequestDto` is a JSON type in the Hyperground wire protocol, defined in the open-source `bba-proto` crate.

**Status:** stable · **Since:** release 0.1.6 or later

## Fields

As sent by the client:

- `author_signature_b64` (string, required)
- `expected_version` (integer, required)
- `mls_epoch` (integer, required)
- `policy_version` (integer, optional, default `0`)
- `protocol_version` (integer, optional, default `1`)
- `re_sealed_ciphertext_b64` (string, required)
- `re_sealed_nonce_b64` (string, required)
- `signature_suite` ([`CipherSuiteId`](/api/schemas/cipher-suite-id/), optional, default `"MlDsa87"`)
- `target_version` (integer, required)

## Used by

- Request body of [`POST /v1/groups/{id}/docs/{name}/rollback`](/api/groups/rollback-living-doc/)

## Related

- [All schemas](/api/schemas/)
- [`openapi.json`](/openapi.json), at `#/components/schemas/RollbackLivingDocRequestDto`
- [REST API overview](/api/)
