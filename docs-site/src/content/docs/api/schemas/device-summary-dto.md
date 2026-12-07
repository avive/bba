---
title: "DeviceSummaryDto"
description: "Wire type DeviceSummaryDto: its JSON fields, types and where the API uses it."
kind: schema
status: beta
since: "api v1"
source: generated
---

`DeviceSummaryDto` is a JSON type in the BBA wire protocol, defined in the open-source `bba-proto` crate.

**Status:** beta · **Since:** api v1

## Fields

As returned by the server. A `null`-able field is still always present.

- `device_id` (string, always present)
- `hpke_suite` ([`CipherSuiteId`](/api/schemas/cipher-suite-id/), always present)
- `issued_at_ms` (integer, always present)
- `label` (string, always present)
- `revoked_at_ms` (integer or null, always present)

## Used by

- Items of the response of [`GET /v1/devices`](/api/identity/list-devices/)
- Response of [`POST /v1/devices`](/api/identity/authorize-additional-device/)

## Related

- [All schemas](/api/schemas/)
- [`openapi.json`](/openapi.json), at `#/components/schemas/DeviceSummaryDto`
- [REST API overview](/api/)
