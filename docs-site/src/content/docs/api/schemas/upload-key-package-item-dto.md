---
title: "UploadKeyPackageItemDto"
description: "Wire type UploadKeyPackageItemDto: One serialized RFC 9420 PQ-MLS `KeyPackage` inside [`UploadKeyPackagesRequestDto`]."
kind: schema
status: stable
since: "release 0.1.6"
source: generated
---

`UploadKeyPackageItemDto` is a JSON type in the Hyperground wire protocol, defined in the open-source `bba-proto` crate. One serialized RFC 9420 PQ-MLS `KeyPackage` inside [`UploadKeyPackagesRequestDto`].

**Status:** stable · **Since:** release 0.1.6 or later

## Fields

As sent by the client:

- `cipher_suite` ([`CipherSuiteId`](/api/schemas/cipher-suite-id/), optional, default `"MlsPqCnsa2Level5"`)
- `is_last_resort` (boolean, optional, default `false`) — When `true`, replaces this device's non-consumable last-resort fallback KeyPackage.
- `key_package_b64` (string, required) — Base64-encoded TLS-serialized RFC 9420 `KeyPackage` (`1..=32_768` decoded bytes).

## Used by

- Field of [`UploadKeyPackagesRequestDto`](/api/schemas/upload-key-packages-request-dto/) (request)

## Related

- [All schemas](/api/schemas/)
- [`openapi.json`](/openapi.json), at `#/components/schemas/UploadKeyPackageItemDto`
- [REST API overview](/api/)
