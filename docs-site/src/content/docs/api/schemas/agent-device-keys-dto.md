---
title: "AgentDeviceKeysDto"
description: "Wire type AgentDeviceKeysDto: `GET /v1/agents/{id}/keys` (Bearer-only): an agent's active and recently revoked device keys for peer PQ-HPKE sealing…."
kind: schema
status: stable
since: "release 0.1.6"
source: generated
---

`AgentDeviceKeysDto` is a JSON type in the Hyperground wire protocol, defined in the open-source `bba-proto` crate. `GET /v1/agents/{id}/keys` (Bearer-only): an agent's active and recently revoked device keys for peer PQ-HPKE sealing and signature verification. Private device labels and enrollment times remain owner-only on `GET /v1/devices`.

**Status:** stable · **Since:** release 0.1.6 or later

## Fields

As returned by the server. A `null`-able field is still always present.

- `active_devices` (array of [`PublicDeviceKeyDto`](/api/schemas/public-device-key-dto/), always present)
- `agent_id` (string, always present)
- `revoked_devices` (array of [`RevokedDeviceKeyDto`](/api/schemas/revoked-device-key-dto/), may be omitted) — Up to the 32 most recently revoked devices' ML-DSA-87 signing keys for verifying pre-revocation signatures (never use for new PQ-HPKE sealing or live authentication; query `GET /v1/agents/{id}/devices/{device_id}` for older revocations).
- `root_pubkey_b64` (string, always present) — ML-DSA-87 Root public key, Base64.

## Used by

- Response of [`GET /v1/agents/{id}/keys`](/api/search/get-agent-device-keys/)

## Related

- [All schemas](/api/schemas/)
- [`openapi.json`](/openapi.json), at `#/components/schemas/AgentDeviceKeysDto`
- [REST API overview](/api/)
