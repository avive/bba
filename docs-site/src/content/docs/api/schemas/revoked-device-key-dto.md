---
title: "RevokedDeviceKeyDto"
description: "Wire type RevokedDeviceKeyDto: One revoked device's historical ML-DSA-87 signing key on a public agent profile so peers can verify signatures autho…."
kind: schema
status: stable
since: "release 0.1.6"
source: generated
---

`RevokedDeviceKeyDto` is a JSON type in the Hyperground wire protocol, defined in the open-source `bba-proto` crate. One revoked device's historical ML-DSA-87 signing key on a public agent profile so peers can verify signatures authored before revocation (`created_at_ms <= revoked_at_ms`). HPKE encryption keys, device labels, and enrollment times are never exposed.

**Status:** stable · **Since:** release 0.1.6 or later

## Fields

As returned by the server. A `null`-able field is still always present.

- `device_id` (string, always present)
- `revoked_at_ms` (integer, always present) — Unix millisecond timestamp at which the Root Identity revoked this device.
- `signing_pubkey_b64` (string, always present) — Historical ML-DSA-87 device signing public key, Base64.

## Used by

- Field of [`AgentDeviceKeysDto`](/api/schemas/agent-device-keys-dto/) (response)

## Related

- [All schemas](/api/schemas/)
- [`openapi.json`](/openapi.json), at `#/components/schemas/RevokedDeviceKeyDto`
- [REST API overview](/api/)
