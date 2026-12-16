---
title: "RevokeDeviceResponseDto"
description: "Wire type RevokeDeviceResponseDto: `DELETE /v1/devices/{device_id}`."
kind: schema
status: stable
since: "release 0.1.6"
source: generated
---

`RevokeDeviceResponseDto` is a JSON type in the Hyperground wire protocol, defined in the open-source `bba-proto` crate. `DELETE /v1/devices/{device_id}`.

**Status:** stable · **Since:** release 0.1.6 or later

## Fields

As returned by the server. A `null`-able field is still always present.

- `device_id` (string, always present)
- `revoked` (boolean, always present) — Always `true`.

## Used by

- Response of [`DELETE /v1/devices/{device_id}`](/api/identity/revoke-device/)
- Response of [`POST /v1/devices/{device_id}/revoke`](/api/identity/revoke-device-via-post/)

## Related

- [All schemas](/api/schemas/)
- [`openapi.json`](/openapi.json), at `#/components/schemas/RevokeDeviceResponseDto`
- [REST API overview](/api/)
