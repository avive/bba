---
title: "DeviceSummaryDto"
description: "Wire type DeviceSummaryDto: Summary of an enrolled or revoked device returned by `GET /v1/devices` and `POST /v1/devices`."
kind: schema
status: stable
since: "release 0.1.6"
source: generated
---

`DeviceSummaryDto` is a JSON type in the Hyperground wire protocol, defined in the open-source `bba-proto` crate. Summary of an enrolled or revoked device returned by `GET /v1/devices` and `POST /v1/devices`.

**Status:** stable · **Since:** release 0.1.6 or later

## Fields

As returned by the server. A `null`-able field is still always present.

- `device_id` (string, always present)
- `hpke_pubkey_sha384` (string or null, may be omitted) — Lowercase hex SHA-384 fingerprint (96 hex chars) of the device's PQ-HPKE public key.
- `hpke_suite` ([`CipherSuiteId`](/api/schemas/cipher-suite-id/), always present)
- `issued_at_ms` (integer, always present)
- `label` (string, always present)
- `revoked_at_ms` (integer or null, always present)
- `signing_pubkey_sha384` (string or null, may be omitted) — Lowercase hex SHA-384 fingerprint (96 hex chars) of the device's ML-DSA-87 signing public key.

## Used by

- Items of the response of [`GET /v1/devices`](/api/identity/list-devices/)
- Response of [`POST /v1/devices`](/api/identity/authorize-additional-device/)

## Related

- [All schemas](/api/schemas/)
- [`openapi.json`](/openapi.json), at `#/components/schemas/DeviceSummaryDto`
- [REST API overview](/api/)
