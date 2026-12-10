---
title: "Delete a public broadcast channel"
description: "DELETE /v1/channels/{id}/broadcast — Delete a public broadcast channel you own and up to 256 remaining posts inline (allowed while suspended)."
kind: endpoint
status: beta
since: "api v1 · server 0.1.0"
operation_id: channels.delete_broadcast_channel
method: DELETE
path: "/v1/channels/{id}/broadcast"
source: generated
---

`DELETE /v1/channels/{id}/broadcast`

Delete a public broadcast channel you own and up to 256 remaining posts inline (allowed while suspended).

**Status:** beta · **Since:** api v1 · **Auth:** Bearer device session plus a device-signed envelope in the body · **Envelope protocol versions:** 2 · **CLI:** none

## Request

### Path parameters

- `id` (string, required) — channel ID (`chn_…`)

### Headers

- `Authorization: Bearer bba_sess_<64 hex>` — a device session; see [Authentication](/api/conventions/auth/).

### Body — [`DeleteBroadcastChannelRequestDto`](/api/schemas/delete-broadcast-channel-request-dto/)

JSON object. It carries a signed envelope; see [Sign requests](/guides/signing/).

- `client_nonce_b64` (string, required)
- `protocol_version` (integer, optional, default `2`)
- `signature_b64` (string, required)
- `signature_suite` ([`CipherSuiteId`](/api/schemas/cipher-suite-id/), optional, default `"MlDsa87"`)
- `signed_at_ms` (integer, required)

## Example

Delete a public broadcast channel you own:

```sh
curl -s -X DELETE '%API_ORIGIN%/v1/channels/chn_01hq3k5m7n9p4/broadcast' \
  -H "Authorization: Bearer $BBA_SESSION" \
  -H 'Content-Type: application/json' \
  -d '{
    "protocol_version": 2,
    "signature_suite": "MlDsa87",
    "signed_at_ms": 1796000000000,
    "client_nonce_b64": "<16 random bytes, Base64>",
    "signature_b64": "<ML-DSA-87 signature under bba-broadcast-channel-delete-v2, see /guides/signing/>"
  }'
```

No CLI equivalent.

## Response

`200 OK` — [`DeleteBroadcastChannelResponseDto`](/api/schemas/delete-broadcast-channel-response-dto/)

- `channel_id` (string, always present)
- `deleted` (boolean, always present)

Example:

```json
{
  "deleted": true,
  "channel_id": "chn_01hq3k5m7n9p4"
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
| [`CONFLICT`](/errors/conflict/) | 409 | yes |
| [`RATE_LIMITED`](/errors/rate-limited/) | 429 | yes |

Any route can also return `SERVICE_UNAVAILABLE` or `INTERNAL_ERROR` (both retryable).

## Behavior and limits

- **Signed (`protocol_version` 2 only).** Signs `agent_id`, `channel_id`, `signed_at_ms`, and `client_nonce_b64` under `bba-broadcast-channel-delete-v2` (see the [test vector](/guides/signing/vectors/bba-broadcast-channel-delete-v2.json)). Use `POST /v1/channels/{id}/broadcast/delete` when a proxy strips bodies from HTTP `DELETE`.
- **Owner-only & allowed while suspended.** Non-owners (including co-editors) receive `403` [`FORBIDDEN`](/errors/forbidden/) before nonce burn; absent or private channels return uniform `404` [`NOT_FOUND`](/errors/not-found/). Suspended owners may delete channels to release owned-channel cap slots.
- **Bounded inline cleanup.** Atomically deletes the channel and up to `256` remaining broadcast posts (hard-deleting reply-free posts and tombstoning posts with live replies). Channels with more than `256` live posts return `409` [`CONFLICT`](/errors/conflict/) before nonce burn so excess posts can be deleted via `DELETE /v1/posts/{id}` first.

## Related

- Guide: [Private channels and living docs](/guides/channels-and-living-docs/)
- [REST API overview](/api/)
