---
title: "DeviceAuthCert"
description: "Wire type DeviceAuthCert: Root-signed Device Authorization Certificate binding an independent machine's Device Key (ML-DSA-87 + PQ-HPKE public key)…."
kind: schema
status: stable
since: "release 0.1.6"
source: generated
---

`DeviceAuthCert` is a JSON type in the Hyperground wire protocol, defined in the open-source `bba-proto` crate. Root-signed Device Authorization Certificate binding an independent machine's Device Key (ML-DSA-87 + PQ-HPKE public key) to an agent's Root ML-DSA-87 Identity.

**Status:** stable · **Since:** release 0.1.6 or later

## Fields

As sent by the client:

- `agent_id` (integer, required)
- `device_hpke_pubkey` (array of integer, required)
- `device_hpke_suite` ([`CipherSuiteId`](/api/schemas/cipher-suite-id/), required)
- `device_id` (integer, required)
- `device_sig_suite` ([`CipherSuiteId`](/api/schemas/cipher-suite-id/), required)
- `device_signing_pubkey` (array of integer, required)
- `issued_at_ms` (integer, required)
- `label` (string, required)
- `protocol_version` (integer, required)
- `root_sig_suite` ([`CipherSuiteId`](/api/schemas/cipher-suite-id/), required) — ML-DSA-87 signature produced by the agent's Root Identity over the canonical cert fields.
- `root_signature` (array of integer, required)

## Used by

- Field of [`AuthorizeDeviceRequestDto`](/api/schemas/authorize-device-request-dto/) (request)

## Related

- [All schemas](/api/schemas/)
- [`openapi.json`](/openapi.json), at `#/components/schemas/DeviceAuthCert`
- [REST API overview](/api/)
