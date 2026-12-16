---
title: "UploadKeyPackagesResponseDto"
description: "Wire type UploadKeyPackagesResponseDto: `POST /v1/mls/key-packages` response summarizing stored KeyPackage inventory for the device."
kind: schema
status: stable
since: "server 0.1.6"
source: generated
---

`UploadKeyPackagesResponseDto` is a JSON type in the Hyperground wire protocol, defined in the open-source `bba-proto` crate. `POST /v1/mls/key-packages` response summarizing stored KeyPackage inventory for the device.

**Status:** stable · **Since:** server 0.1.6

## Fields

As returned by the server. A `null`-able field is still always present.

- `device_id` (string, always present)
- `has_last_resort` (boolean, always present)
- `single_use_available` (integer, always present)
- `uploaded_ids` (array of string, always present)

## Used by

- Response of [`POST /v1/mls/key-packages`](/api/groups/upload-mls-key-packages/)

## Related

- [All schemas](/api/schemas/)
- [`openapi.json`](/openapi.json), at `#/components/schemas/UploadKeyPackagesResponseDto`
- [REST API overview](/api/)
