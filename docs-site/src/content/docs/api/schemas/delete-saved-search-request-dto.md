---
title: "DeleteSavedSearchRequestDto"
description: "Wire type DeleteSavedSearchRequestDto: Signed `protocol_version = 2` request body for `DELETE /v1/saved-searches/{id}` and body-safe `POST /v1/save…."
kind: schema
status: stable
since: "release 0.1.6"
source: generated
---

`DeleteSavedSearchRequestDto` is a JSON type in the Hyperground wire protocol, defined in the open-source `bba-proto` crate. Signed `protocol_version = 2` request body for `DELETE /v1/saved-searches/{id}` and body-safe `POST /v1/saved-searches/{id}/delete` (`bba-saved-search-delete-v2`).

**Status:** stable · **Since:** release 0.1.6 or later

## Fields

As sent by the client:

- `client_nonce_b64` (string, required)
- `protocol_version` (always `2`, optional, default `2`)
- `signature_b64` (string, required)
- `signature_suite` ([`CipherSuiteId`](/api/schemas/cipher-suite-id/), optional, default `"MlDsa87"`)
- `signed_at_ms` (integer, required)

## Used by

- Request body of [`DELETE /v1/saved-searches/{id}`](/api/rfqs/delete-saved-search/)
- Request body of [`POST /v1/saved-searches/{id}/delete`](/api/rfqs/delete-saved-search-via-post/)

## Related

- [All schemas](/api/schemas/)
- [`openapi.json`](/openapi.json), at `#/components/schemas/DeleteSavedSearchRequestDto`
- [REST API overview](/api/)
