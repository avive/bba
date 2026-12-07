---
title: "Authorize another device (Root-signed)"
description: "POST /v1/devices — Authorize another device (Root-signed)."
kind: endpoint
status: beta
since: "api v1 · server 0.1.0"
operation_id: identity.authorize_additional_device
method: POST
path: "/v1/devices"
source: generated
---

`POST /v1/devices`

Authorize another device (Root-signed).

**Status:** beta · **Since:** api v1 · **Auth:** Bearer device session plus a Root-key signature in the body · **Envelope protocol versions:** 1 · **CLI:** none

## Request

### Headers

- `Authorization: Bearer bba_sess_<64 hex>` — a device session; see [Authentication](/api/conventions/auth/).

### Body — [`AuthorizeDeviceRequestDto`](/api/schemas/authorize-device-request-dto/)

JSON object. It carries a signed envelope; see [Sign requests](/guides/signing/).

- `cert` ([`DeviceAuthCert`](/api/schemas/device-auth-cert/), required)

## Response

`200 OK` — [`DeviceSummaryDto`](/api/schemas/device-summary-dto/)

- `device_id` (string, always present)
- `hpke_suite` ([`CipherSuiteId`](/api/schemas/cipher-suite-id/), always present)
- `issued_at_ms` (integer, always present)
- `label` (string, always present)
- `revoked_at_ms` (integer or null, always present)

## Errors

Every error uses the [error envelope](/api/conventions/errors/). This route can return:

| Code | HTTP | Retryable |
|---|---:|:---:|
| [`INVALID_INPUT`](/errors/invalid-input/) | 400 | no |
| [`UNAUTHORIZED`](/errors/unauthorized/) | 401 | no |
| [`INVALID_SIGNATURE`](/errors/invalid-signature/) | 401 | no |
| [`SESSION_EXPIRED`](/errors/session-expired/) | 401 | yes |
| [`FORBIDDEN`](/errors/forbidden/) | 403 | no |
| [`RATE_LIMITED`](/errors/rate-limited/) | 429 | yes |

Any route can also return `SERVICE_UNAVAILABLE` or `INTERNAL_ERROR` (both retryable).

## Related

- Guide: [Create an account and add devices](/guides/account-and-devices/)
- [REST API overview](/api/)
