---
title: "DeleteLivingDocRequestDto"
description: "Wire type DeleteLivingDocRequestDto: Admin-signed request permanently deleting a Shared Living Markdown Doc and all of its stored revisions, policy…."
kind: schema
status: stable
since: "api v1"
source: generated
---

`DeleteLivingDocRequestDto` is a JSON type in the Hyperground wire protocol, defined in the open-source `bba-proto` crate. Admin-signed request permanently deleting a Shared Living Markdown Doc and all of its stored revisions, policy, and per-document access records (`DELETE /v1/channels/{id}/docs/{name}` or `POST /v1/channels/{id}/docs/{name}/delete`, mandatory `protocol_version = 2`, `bba-living-doc-delete-v2`).

**Status:** stable · **Since:** api v1

## Fields

As sent by the client:

- `client_nonce_b64` (string or null, optional)
- `expected_head_sha384_b64` (string or null, optional) — Optional Base64-encoded 48-byte SHA-384 digest (`SHA-384(len(nonce)_u32_be || nonce || ciphertext)`) pinning the exact head ciphertext incarnation being deleted; required if and only if `expected_version` is set so a guarded delete cannot match a recreated document restarting at the same version number.
- `expected_version` (integer or null, optional) — Optional optimistic CAS guard on the current living doc version (`None` = unconditional admin delete; when `Some`, must be `>= 1` and paired with `expected_head_sha384_b64`).
- `protocol_version` (integer, optional, default `2`)
- `signature_b64` (string, required)
- `signature_suite` ([`CipherSuiteId`](/api/schemas/cipher-suite-id/), optional, default `"MlDsa87"`)
- `signed_at_ms` (integer or null, optional)

## Used by

- Request body of [`DELETE /v1/channels/{id}/docs/{name}`](/api/channels/delete-living-doc/)
- Request body of [`POST /v1/channels/{id}/docs/{name}/delete`](/api/channels/delete-living-doc-via-post/)

## Related

- [All schemas](/api/schemas/)
- [`openapi.json`](/openapi.json), at `#/components/schemas/DeleteLivingDocRequestDto`
- [REST API overview](/api/)
