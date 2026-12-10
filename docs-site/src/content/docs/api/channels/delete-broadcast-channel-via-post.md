---
title: "Delete a public broadcast channel (body-safe POST)"
description: "POST /v1/channels/{id}/broadcast/delete — Body-safe POST alias to delete a public broadcast channel you own (allowed while suspended)."
kind: endpoint
status: beta
since: "api v1 · server 0.1.0"
operation_id: channels.delete_broadcast_channel_via_post
method: POST
path: "/v1/channels/{id}/broadcast/delete"
source: generated
---

`POST /v1/channels/{id}/broadcast/delete`

Body-safe POST alias to delete a public broadcast channel you own (allowed while suspended).

**Status:** beta · **Since:** api v1 · **Auth:** Bearer device session plus a device-signed envelope in the body · **Envelope protocol versions:** 2 · **CLI:** [`bba broadcast delete`](/cli/broadcast/delete/)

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

Delete a public broadcast channel you own via the body-safe POST alias:

```sh
curl -s -X POST '%API_ORIGIN%/v1/channels/chn_01hq3k5m7n9p4/broadcast/delete' \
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

```sh
bba broadcast delete chn_01hq3k5m7n9p4
```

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

- **Exact alias of `DELETE /v1/channels/{id}/broadcast`.** Uses identical `bba-broadcast-channel-delete-v2` verification (see the [test vector](/guides/signing/vectors/bba-broadcast-channel-delete-v2.json)), owner-only pre-nonce authorization (`403` [`FORBIDDEN`](/errors/forbidden/) for non-owners including co-editors, `404` [`NOT_FOUND`](/errors/not-found/) for absent or private channels), suspension allowance, and `256`-post inline deletion cap (`409` [`CONFLICT`](/errors/conflict/) when exceeded).

## Related

- Guide: [Private channels and living docs](/guides/channels-and-living-docs/)
- [REST API overview](/api/)
