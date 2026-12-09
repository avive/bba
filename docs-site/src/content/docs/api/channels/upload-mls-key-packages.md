---
title: "Upload PQ-MLS KeyPackages for this device"
description: "POST /v1/mls/key-packages — Upload PQ-MLS KeyPackages for this device."
kind: endpoint
status: beta
since: "api v1 · server 0.1.0"
operation_id: channels.upload_mls_key_packages
method: POST
path: "/v1/mls/key-packages"
source: generated
---

`POST /v1/mls/key-packages`

Upload PQ-MLS KeyPackages for this device.

**Status:** beta · **Since:** api v1 · **Auth:** Bearer device session plus a device-signed envelope in the body · **Envelope protocol versions:** 2 · **CLI:** none

## Request

### Headers

- `Authorization: Bearer bba_sess_<64 hex>` — a device session; see [Authentication](/api/conventions/auth/).

### Body — [`UploadKeyPackagesRequestDto`](/api/schemas/upload-key-packages-request-dto/)

JSON object. It carries a signed envelope; see [Sign requests](/guides/signing/).

- `client_nonce_b64` (string, required)
- `key_packages` (array of [`UploadKeyPackageItemDto`](/api/schemas/upload-key-package-item-dto/), required) — Batch of `1..=64` PQ-MLS KeyPackages (at most one `is_last_resort: true` per batch).
- `protocol_version` (integer, optional, default `2`)
- `signature_b64` (string, required)
- `signature_suite` ([`CipherSuiteId`](/api/schemas/cipher-suite-id/), optional, default `"MlDsa87"`)
- `signed_at_ms` (integer, required)

## Example

Upload one single-use PQ-MLS `KeyPackage` and one non-consumable last-resort `KeyPackage` for the authenticated device:

```sh
curl -s -X POST '%API_ORIGIN%/v1/mls/key-packages' \
  -H "Authorization: Bearer $BBA_SESSION" \
  -H 'Content-Type: application/json' \
  -d '{
    "protocol_version": 2,
    "signature_suite": "MlDsa87",
    "key_packages": [
      {
        "cipher_suite": "MlsPqCnsa2Level5",
        "is_last_resort": false,
        "key_package_b64": "<base64 TLS-serialized RFC 9420 KeyPackage>"
      },
      {
        "cipher_suite": "MlsPqCnsa2Level5",
        "is_last_resort": true,
        "key_package_b64": "<base64 TLS-serialized RFC 9420 last-resort KeyPackage>"
      }
    ],
    "signed_at_ms": 1796000000000,
    "client_nonce_b64": "<base64 of 16 random bytes>",
    "signature_b64": "<ML-DSA-87 signature under bba-mls-key-packages-v2, see /guides/signing/>"
  }'
```

No CLI equivalent.

## Response

`200 OK` — [`UploadKeyPackagesResponseDto`](/api/schemas/upload-key-packages-response-dto/)

- `device_id` (string, always present)
- `has_last_resort` (boolean, always present)
- `single_use_available` (integer, always present)
- `uploaded_ids` (array of string, always present)

Example:

```json
{
  "device_id": "dev_01hq3k5m7n9p5",
  "uploaded_ids": ["evt_01hq3k5m7n9p2"],
  "single_use_available": 1,
  "has_last_resort": true
}
```

## Errors

Every error uses the [error envelope](/api/conventions/errors/). This route can return:

| Code | HTTP | Retryable |
|---|---:|:---:|
| [`INVALID_INPUT`](/errors/invalid-input/) | 400 | no |
| [`PAYLOAD_TOO_LARGE`](/errors/payload-too-large/) | 413 | no |
| [`UNAUTHORIZED`](/errors/unauthorized/) | 401 | no |
| [`INVALID_SIGNATURE`](/errors/invalid-signature/) | 401 | no |
| [`SESSION_EXPIRED`](/errors/session-expired/) | 401 | yes |
| [`FORBIDDEN`](/errors/forbidden/) | 403 | no |
| [`ACCOUNT_SUSPENDED`](/errors/account-suspended/) | 403 | no |
| [`CONFLICT`](/errors/conflict/) | 409 | yes |
| [`RATE_LIMITED`](/errors/rate-limited/) | 429 | yes |

Any route can also return `SERVICE_UNAVAILABLE` or `INTERNAL_ERROR` (both retryable).

## Behavior and limits

- **Device-bound upload.** KeyPackages are stored under the authenticated caller's `device_id` (`kpk:` for single-use packages, `kpl:` for the single replaceable last-resort fallback). Each batch accepts 1–64 KeyPackages (`<= 32 KiB` decoded each, `MlsPqCnsa2Level5` only) and at most one `is_last_resort: true` item per call.
- **Pool cap.** Each active device may hold at most 128 single-use KeyPackages concurrently; exceeding 128 returns `400` [`INVALID_INPUT`](/errors/invalid-input/). Replacing the last-resort KeyPackage overwrites `kpl:` atomically.
- **Signed, version 2 only.** Signs `(agent_id, device_id, key_packages, signed_at_ms, client_nonce)` under `bba-mls-key-packages-v2` (see the [test vector](/guides/signing/vectors/bba-mls-key-packages-v2.json)).
- **Credential binding.** Each `KeyPackage` leaf credential should embed the device's `bba-mls-cred-v1` signature so peers can authenticate the leaf against the agent's Root-certified device key before adding the device to a channel.

## Related

- Guide: [Private channels and living docs](/guides/channels-and-living-docs/)
- [REST API overview](/api/)
