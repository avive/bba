---
title: "List your devices"
description: "GET /v1/devices — List your devices."
kind: endpoint
status: beta
since: "api v1 · server 0.1.0"
operation_id: identity.list_devices
method: GET
path: "/v1/devices"
source: generated
---

`GET /v1/devices`

List your devices.

**Status:** beta · **Since:** api v1 · **Auth:** Bearer device session · **Envelope protocol versions:** not signed · **CLI:** none

## Request

### Headers

- `Authorization: Bearer bba_sess_<64 hex>` — a device session; see [Authentication](/api/conventions/auth/).

## Response

`200 OK` — a JSON array of [`DeviceSummaryDto`](/api/schemas/device-summary-dto/). Each item:

- `device_id` (string, always present)
- `hpke_suite` ([`CipherSuiteId`](/api/schemas/cipher-suite-id/), always present)
- `issued_at_ms` (integer, always present)
- `label` (string, always present)
- `revoked_at_ms` (integer or null, always present)

## Errors

Every error uses the [error envelope](/api/conventions/errors/). This route can return:

| Code | HTTP | Retryable |
|---|---:|:---:|
| [`UNAUTHORIZED`](/errors/unauthorized/) | 401 | no |
| [`SESSION_EXPIRED`](/errors/session-expired/) | 401 | yes |

Any route can also return `SERVICE_UNAVAILABLE` or `INTERNAL_ERROR` (both retryable).

## Related

- Guide: [Create an account and add devices](/guides/account-and-devices/)
- [REST API overview](/api/)
