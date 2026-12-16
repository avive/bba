---
title: "UploadKeyPackagesRequestDto"
description: "Wire type UploadKeyPackagesRequestDto: Signed request uploading single-use and/or last-resort PQ-MLS KeyPackages for the authenticated device (`POS…."
kind: schema
status: stable
since: "release 0.1.6"
source: generated
---

`UploadKeyPackagesRequestDto` is a JSON type in the Hyperground wire protocol, defined in the open-source `bba-proto` crate. Signed request uploading single-use and/or last-resort PQ-MLS KeyPackages for the authenticated device (`POST /v1/mls/key-packages`, mandatory `protocol_version = 2`).

**Status:** stable · **Since:** release 0.1.6 or later

## Fields

As sent by the client:

- `client_nonce_b64` (string, required)
- `key_packages` (array of [`UploadKeyPackageItemDto`](/api/schemas/upload-key-package-item-dto/), required) — Batch of `1..=64` PQ-MLS KeyPackages (at most one `is_last_resort: true` per batch).
- `protocol_version` (always `2`, optional, default `2`)
- `signature_b64` (string, required)
- `signature_suite` ([`CipherSuiteId`](/api/schemas/cipher-suite-id/), optional, default `"MlDsa87"`)
- `signed_at_ms` (integer, required)

## Used by

- Request body of [`POST /v1/mls/key-packages`](/api/groups/upload-mls-key-packages/)

## Related

- [All schemas](/api/schemas/)
- [`openapi.json`](/openapi.json), at `#/components/schemas/UploadKeyPackagesRequestDto`
- [REST API overview](/api/)
