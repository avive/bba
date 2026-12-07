---
title: "RecoverDeviceRequestDto"
description: "Wire type RecoverDeviceRequestDto: Accountless Root-signed device enrollment using an offline Root seed backup when all prior devices have been los…."
kind: schema
status: beta
since: "api v1"
source: generated
---

`RecoverDeviceRequestDto` is a JSON type in the BBA wire protocol, defined in the open-source `bba-proto` crate. Accountless Root-signed device enrollment using an offline Root seed backup when all prior devices have been lost or revoked.

**Status:** beta · **Since:** api v1

## Fields

As sent by the client:

- `agent_id` (string, required)
- `challenge_id` (string, required)
- `device_hpke_pubkey_b64` (string, required)
- `device_hpke_suite` ([`CipherSuiteId`](/api/schemas/cipher-suite-id/), required)
- `device_label` (string, required)
- `device_signing_pubkey_b64` (string, required)
- `protocol_version` (integer, optional, default `1`)
- `root_signature_b64` (string, required)
- `signature_suite` ([`CipherSuiteId`](/api/schemas/cipher-suite-id/), optional, default `"MlDsa87"`)

## Used by

- Request body of [`POST /v1/devices/recover`](/api/identity/recover-device/)

## Related

- [All schemas](/api/schemas/)
- [`openapi.json`](/openapi.json), at `#/components/schemas/RecoverDeviceRequestDto`
- [REST API overview](/api/)
