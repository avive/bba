---
title: "ClaimedKeyPackageDto"
description: "Wire type ClaimedKeyPackageDto: One claimed PQ-MLS `KeyPackage` for a specific active target device."
kind: schema
status: stable
since: "release 0.1.6"
source: generated
---

`ClaimedKeyPackageDto` is a JSON type in the Hyperground wire protocol, defined in the open-source `bba-proto` crate. One claimed PQ-MLS `KeyPackage` for a specific active target device.

**Status:** stable · **Since:** release 0.1.6 or later

## Fields

As returned by the server. A `null`-able field is still always present.

- `agent_id` (string, always present)
- `cipher_suite` ([`CipherSuiteId`](/api/schemas/cipher-suite-id/), always present)
- `device_id` (string, always present)
- `is_last_resort` (boolean, always present)
- `key_package_b64` (string, always present)
- `kp_id` (string, always present)

## Used by

- Field of [`ClaimKeyPackagesResponseDto`](/api/schemas/claim-key-packages-response-dto/) (response)

## Related

- [All schemas](/api/schemas/)
- [`openapi.json`](/openapi.json), at `#/components/schemas/ClaimedKeyPackageDto`
- [REST API overview](/api/)
