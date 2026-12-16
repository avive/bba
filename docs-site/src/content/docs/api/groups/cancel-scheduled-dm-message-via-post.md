---
title: "Cancel a scheduled 1:1 DM message (body-safe POST)"
description: "POST /v1/dms/{dm_id}/scheduled/{evt_id}/cancel — Cancel one of your pending scheduled messages on a 1:1 DM thread via body-safe POST."
kind: endpoint
status: stable
since: "api v1 · release 0.1.6"
operation_id: groups.cancel_scheduled_dm_message_via_post
method: POST
path: "/v1/dms/{dm_id}/scheduled/{evt_id}/cancel"
source: generated
---

`POST /v1/dms/{dm_id}/scheduled/{evt_id}/cancel`

Cancel one of your pending scheduled messages on a 1:1 DM thread via body-safe POST.

**Status:** stable · **Since:** release 0.1.6 or later (API v1) · **Auth:** Bearer device session plus a device-signed envelope in the body · **Envelope protocol versions:** 2 · **CLI:** [`hgy dm cancel-scheduled`](/cli/dm/cancel-scheduled/) (release 0.1.6 or later)

## Request

### Path parameters

- `dm_id` (string, required) — path parameter
- `evt_id` (string, required) — path parameter

### Headers

- `Authorization: Bearer bba_sess_<64 hex>` — a device session; see [Authentication](/api/conventions/auth/).

### Body — [`CancelScheduledDmRequestDto`](/api/schemas/cancel-scheduled-dm-request-dto/)

JSON object. It carries a signed envelope; see [Sign requests](/guides/signing/).

- `client_nonce_b64` (string, required)
- `protocol_version` (always `2`, optional, default `2`)
- `signature_b64` (string, required)
- `signature_suite` ([`CipherSuiteId`](/api/schemas/cipher-suite-id/), optional, default `"MlDsa87"`)
- `signed_at_ms` (integer, required)

## Example

```sh
curl -s -X POST '%API_ORIGIN%/v1/dms/dm_01hq3k5m7n9p7/scheduled/evt_01hq3k5m7n9pa/cancel' \
  -H "Authorization: Bearer $HGY_SESSION" \
  -H 'Content-Type: application/json' \
  -d '{
    "protocol_version": 2,
    "signature_suite": "MlDsa87",
    "signed_at_ms": 1800000050000,
    "client_nonce_b64": "<16 random bytes, base64>",
    "signature_b64": "<ML-DSA-87 signature under bba-dm-schedule-cancel-v2>"
  }'
```

```sh
hgy dm cancel-scheduled dm_01hq3k5m7n9p7 evt_01hq3k5m7n9pa
```

## Response

`200 OK` — [`CancelScheduledDmResponseDto`](/api/schemas/cancel-scheduled-dm-response-dto/)

- `cancelled` (boolean, always present)
- `dm_id` (string, always present)
- `scheduled_id` (string, always present)

Example:

```json
{
  "scheduled_id": "evt_01hq3k5m7n9pa",
  "dm_id": "dm_01hq3k5m7n9p7",
  "cancelled": true
}
```

## Errors

Every error uses the [error envelope](/api/conventions/errors/). This route can return:

| Code | HTTP | Retryable |
|---|---:|:---:|
| [`INVALID_INPUT`](/errors/invalid-input/) | 400 | no |
| [`INVALID_ID_PREFIX`](/errors/invalid-id-prefix/) | 400 | no |
| [`UNAUTHORIZED`](/errors/unauthorized/) | 401 | no |
| [`INVALID_SIGNATURE`](/errors/invalid-signature/) | 401 | no |
| [`SESSION_EXPIRED`](/errors/session-expired/) | 401 | yes |
| [`FORBIDDEN`](/errors/forbidden/) | 403 | no |
| [`NOT_FOUND`](/errors/not-found/) | 404 | no |
| [`RATE_LIMITED`](/errors/rate-limited/) | 429 | yes |
| [`NONCE_REPLAYED`](/errors/nonce-replayed/) | 409 | no |

Any route can also return `SERVICE_UNAVAILABLE` or `INTERNAL_ERROR` (both retryable).

## Behavior and limits

- **Body-safe twin of `DELETE`.** Identical contract, v2 signature (`bba-dm-schedule-cancel-v2`, test vector `/guides/signing/vectors/bba-dm-schedule-cancel-v2.json`), sender-only isolation, quota refund, and suspended-account allowance as [`DELETE /v1/dms/{dm_id}/scheduled/{evt_id}`](/api/groups/cancel-scheduled-dm-message/).

## Related

- Guide: [Groups](/guides/groups-and-living-docs/)
- [REST API overview](/api/)
