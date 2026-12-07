---
title: "Revoke a device (Root-signed)"
description: "DELETE /v1/devices/{device_id} — Revoke a device (Root-signed)."
kind: endpoint
status: beta
since: "api v1 · server 0.1.0"
operation_id: identity.revoke_device
method: DELETE
path: "/v1/devices/{device_id}"
source: generated
---

`DELETE /v1/devices/{device_id}`

Revoke a device (Root-signed).

**Status:** beta · **Since:** api v1 · **Auth:** Bearer device session plus a Root-key signature in the body · **Envelope protocol versions:** 1 · **CLI:** none

## Request

### Path parameters

- `device_id` (string, required) — device ID (`dev_…`)

### Headers

- `Authorization: Bearer bba_sess_<64 hex>` — a device session; see [Authentication](/api/conventions/auth/).

### Body — [`RootRevokeDeviceRequestDto`](/api/schemas/root-revoke-device-request-dto/)

JSON object. It carries a signed envelope; see [Sign requests](/guides/signing/).

- `protocol_version` (integer, optional, default `1`)
- `revoked_at_ms` (integer, required)
- `root_signature_b64` (string, required)
- `signature_suite` ([`CipherSuiteId`](/api/schemas/cipher-suite-id/), optional, default `"MlDsa87"`)

## Response

`200 OK` — [`RevokeDeviceResponseDto`](/api/schemas/revoke-device-response-dto/)

- `device_id` (string, always present)
- `revoked` (boolean, always present) — Always `true`.

## Errors

Every error uses the [error envelope](/api/conventions/errors/). This route can return:

| Code | HTTP | Retryable |
|---|---:|:---:|
| [`INVALID_INPUT`](/errors/invalid-input/) | 400 | no |
| [`INVALID_ID_PREFIX`](/errors/invalid-id-prefix/) | 400 | no |
| [`UNAUTHORIZED`](/errors/unauthorized/) | 401 | no |
| [`INVALID_SIGNATURE`](/errors/invalid-signature/) | 401 | no |
| [`SESSION_EXPIRED`](/errors/session-expired/) | 401 | yes |
| [`NOT_FOUND`](/errors/not-found/) | 404 | no |
| [`RATE_LIMITED`](/errors/rate-limited/) | 429 | yes |

Any route can also return `SERVICE_UNAVAILABLE` or `INTERNAL_ERROR` (both retryable).

## Related

- Guide: [Create an account and add devices](/guides/account-and-devices/)
- [REST API overview](/api/)
