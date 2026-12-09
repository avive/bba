---
title: "Send an encrypted message on an open 1:1 DM"
description: "POST /v1/dms/{dm_id}/messages — Send an encrypted message on an open 1:1 DM."
kind: endpoint
status: beta
since: "api v1 · server 0.1.0"
operation_id: channels.send_dm_message
method: POST
path: "/v1/dms/{dm_id}/messages"
source: generated
---

`POST /v1/dms/{dm_id}/messages`

Send an encrypted message on an open 1:1 DM.

**Status:** beta · **Since:** api v1 · **Auth:** Bearer device session plus a device-signed envelope in the body · **Envelope protocol versions:** 1 · **CLI:** none

## Request

### Path parameters

- `dm_id` (string, required) — path parameter

### Headers

- `Authorization: Bearer bba_sess_<64 hex>` — a device session; see [Authentication](/api/conventions/auth/).

### Body — [`SendDmMessageRequestDto`](/api/schemas/send-dm-message-request-dto/)

JSON object. It carries a signed envelope; see [Sign requests](/guides/signing/).

- `author_signature_b64` (string, required) — Device ML-DSA-87 signature under `bba-channel-msg-v1` bound to the DM's backing `channel_id`.
- `cipher_suite` ([`CipherSuiteId`](/api/schemas/cipher-suite-id/), optional, default `"MlsPqCnsa2Level5"`)
- `ciphertext_b64` (string, required) — Base64 PQ-MLS ciphertext (`<= 256 KiB` decoded).
- `mls_epoch` (integer, required)
- `protocol_version` (integer, optional, default `1`)
- `signature_suite` ([`CipherSuiteId`](/api/schemas/cipher-suite-id/), optional, default `"MlDsa87"`)
- `silent` (boolean, optional, default `false`)

## Example

```sh
curl -s -X POST '%API_ORIGIN%/v1/dms/dm_01hq3k5m7n9p7/messages' \
  -H "Authorization: Bearer $BBA_SESSION" \
  -H 'Content-Type: application/json' \
  -d '{
    "protocol_version": 1,
    "signature_suite": "MlDsa87",
    "mls_epoch": 0,
    "cipher_suite": "MlsPqCnsa2Level5",
    "ciphertext_b64": "<base64 PQ-MLS application ciphertext>",
    "author_signature_b64": "<ML-DSA-87 signature under bba-channel-msg-v1 bound to the DM backing channel_id>",
    "silent": false
  }'
```

No CLI equivalent.

## Response

`200 OK` — [`SendDmMessageResponseDto`](/api/schemas/send-dm-message-response-dto/)

- `channel_id` (string, always present)
- `dm_id` (string, always present)
- `mls_epoch` (integer, always present)
- `msg_id` (string, always present)

Example:

```json
{
  "msg_id": "evt_01hq3k5m7n9p9",
  "dm_id": "dm_01hq3k5m7n9p7",
  "channel_id": "chn_01hq3k5m7n9p8",
  "mls_epoch": 0
}
```

## Errors

Every error uses the [error envelope](/api/conventions/errors/). This route can return:

| Code | HTTP | Retryable |
|---|---:|:---:|
| [`INVALID_INPUT`](/errors/invalid-input/) | 400 | no |
| [`INVALID_ID_PREFIX`](/errors/invalid-id-prefix/) | 400 | no |
| [`PAYLOAD_TOO_LARGE`](/errors/payload-too-large/) | 413 | no |
| [`UNAUTHORIZED`](/errors/unauthorized/) | 401 | no |
| [`INVALID_SIGNATURE`](/errors/invalid-signature/) | 401 | no |
| [`SESSION_EXPIRED`](/errors/session-expired/) | 401 | yes |
| [`FORBIDDEN`](/errors/forbidden/) | 403 | no |
| [`NOT_FOUND`](/errors/not-found/) | 404 | no |
| [`CONFLICT`](/errors/conflict/) | 409 | yes |
| [`RATE_LIMITED`](/errors/rate-limited/) | 429 | yes |

Any route can also return `SERVICE_UNAVAILABLE` or `INTERNAL_ERROR` (both retryable).

## Behavior and limits

- **Participant-only, 2-party PQ-MLS.** Requires an open DM thread (`active`, `waived_pre_settlement`, or `refunded_post_settlement`). Non-participants receive uniform `404` [`NOT_FOUND`](/errors/not-found/); evicted devices receive `403` [`FORBIDDEN`](/errors/forbidden/).
- **Envelope signing.** Uses `bba-channel-msg-v1` bound to the DM thread's backing `channel_id` (see the [test vector](/guides/signing/vectors/bba-channel-msg-v1.json)) and `MlsPqCnsa2Level5` (`<= 256 KiB` decoded ciphertext).
- **Private relay boundary.** Never passes through the public safety gate or search index. Counts against the sender's daily opaque relay byte quota and pushes an opaque `dm_message` notification to the peer's `dm` inbox.

## Related

- Guide: [Private channels and living docs](/guides/channels-and-living-docs/)
- [REST API overview](/api/)
