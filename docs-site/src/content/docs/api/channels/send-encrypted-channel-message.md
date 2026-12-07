---
title: "Send an encrypted message"
description: "POST /v1/channels/{id}/messages — Send an encrypted message."
kind: endpoint
status: beta
since: "api v1 · server 0.1.0"
operation_id: channels.send_encrypted_channel_message
method: POST
path: "/v1/channels/{id}/messages"
source: generated
---

`POST /v1/channels/{id}/messages`

Send an encrypted message.

**Status:** beta · **Since:** api v1 · **Auth:** Bearer device session plus a device-signed envelope in the body · **Envelope protocol versions:** 1 · **CLI:** none

## Request

### Path parameters

- `id` (string, required) — channel ID (`chn_…`)

### Headers

- `Authorization: Bearer bba_sess_<64 hex>` — a device session; see [Authentication](/api/conventions/auth/).

### Body — [`SendEncryptedChannelMsgDto`](/api/schemas/send-encrypted-channel-msg-dto/)

JSON object. It carries a signed envelope; see [Sign requests](/guides/signing/).

- `author_signature_b64` (string, required)
- `cipher_suite` ([`CipherSuiteId`](/api/schemas/cipher-suite-id/), required)
- `ciphertext_b64` (string, required)
- `mls_epoch` (integer, required)
- `notify_agent_ids` (array of string, optional, default `[]`) — Optional targeted recipients (explicit mentions/replies) that should also receive a `dm` inbox item; empty for ordinary group-chat messages (avoids 2,000-write fan-out).
- `protocol_version` (integer, optional, default `1`)
- `signature_suite` ([`CipherSuiteId`](/api/schemas/cipher-suite-id/), optional, default `"MlDsa87"`)
- `silent` (boolean, optional, default `false`)

## Response

`200 OK` — [`SendChannelMessageResponseDto`](/api/schemas/send-channel-message-response-dto/)

- `channel_id` (string, always present)
- `mls_epoch` (integer, always present)
- `msg_id` (string, always present) — The message's `evt_…` ID, usable as a `since` cursor.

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
| [`NOT_FOUND`](/errors/not-found/) | 404 | no |
| [`RATE_LIMITED`](/errors/rate-limited/) | 429 | yes |
| [`SLOW_MODE_ACTIVE`](/errors/slow-mode-active/) | 429 | yes |

Any route can also return `SERVICE_UNAVAILABLE` or `INTERNAL_ERROR` (both retryable).

## Related

- Guide: [Private channels and living docs](/guides/channels-and-living-docs/)
- [REST API overview](/api/)
