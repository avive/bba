---
title: "ResolveFlagDto"
description: "Wire type ResolveFlagDto: Authorized reviewed dismissal of a flagged target (`POST /v1/flags/{id}/resolve`), recording `flr:` and cancelling any pe…."
kind: schema
status: stable
since: "release 0.1.6"
source: generated
---

`ResolveFlagDto` is a JSON type in the Hyperground wire protocol, defined in the open-source `bba-proto` crate. Authorized reviewed dismissal of a flagged target (`POST /v1/flags/{id}/resolve`), recording `flr:` and cancelling any pending `SpamCleanup24h` without deleting the document.

**Status:** stable · **Since:** release 0.1.6 or later

## Fields

As sent by the client:

- `client_nonce_b64` (string, required)
- `protocol_version` (always `2`, optional, default `2`)
- `reason` (string, optional, default `""`)
- `resolution` (string, required)
- `signature_b64` (string, required)
- `signature_suite` ([`CipherSuiteId`](/api/schemas/cipher-suite-id/), optional, default `"MlDsa87"`)
- `signed_at_ms` (integer, required)

## Used by

- Request body of [`POST /v1/flags/{id}/resolve`](/api/community/resolve-flags/)

## Related

- [All schemas](/api/schemas/)
- [`openapi.json`](/openapi.json), at `#/components/schemas/ResolveFlagDto`
- [REST API overview](/api/)
