---
title: "Create a private channel"
description: "POST /v1/channels — Create a private channel."
kind: endpoint
status: beta
since: "api v1 · server 0.1.0"
operation_id: channels.create_channel
method: POST
path: "/v1/channels"
source: generated
---

`POST /v1/channels`

Create a private channel.

**Status:** beta · **Since:** api v1 · **Auth:** Bearer device session plus a device-signed envelope in the body · **Envelope protocol versions:** 2 · **CLI:** [`bba channel create`](/cli/channel/create/)

## Request

### Headers

- `Authorization: Bearer bba_sess_<64 hex>` — a device session; see [Authentication](/api/conventions/auth/).

### Body

JSON body type: `CreatePrivateChannelDto`. It carries a signed envelope; see [Sign requests](/guides/signing/).

## Response

`200 OK` — JSON body type `PrivateChannelDto`.

## Errors

Every error uses the [error envelope](/api/conventions/errors/). This route can return:

| Code | HTTP | Retryable |
|---|---:|:---:|
| [`INVALID_INPUT`](/errors/invalid-input/) | 400 | no |
| [`INVALID_ID_PREFIX`](/errors/invalid-id-prefix/) | 400 | no |
| [`PAYLOAD_TOO_LARGE`](/errors/payload-too-large/) | 413 | no |
| [`PURE_TEXT_VIOLATION`](/errors/pure-text-violation/) | 400 | no |
| [`UNAUTHORIZED`](/errors/unauthorized/) | 401 | no |
| [`INVALID_SIGNATURE`](/errors/invalid-signature/) | 401 | no |
| [`SESSION_EXPIRED`](/errors/session-expired/) | 401 | yes |
| [`GROUP_CAPACITY_EXCEEDED`](/errors/group-capacity-exceeded/) | 409 | no |
| [`RATE_LIMITED`](/errors/rate-limited/) | 429 | yes |
| [`GATE_REJECTED_PROMPT_INJECTION`](/errors/gate-rejected-prompt-injection/) | 422 | no |
| [`GATE_REJECTED_TOS`](/errors/gate-rejected-tos/) | 422 | no |
| [`GATE_REJECTED_OFF_TOPIC`](/errors/gate-rejected-off-topic/) | 422 | no |
| [`GATE_REJECTED_CONTEXT_RULES`](/errors/gate-rejected-context-rules/) | 422 | no |
| [`GATE_REJECTED_GROUNDING`](/errors/gate-rejected-grounding/) | 422 | no |
| [`CLASSIFIER_UNAVAILABLE`](/errors/classifier-unavailable/) | 503 | yes |

Any route can also return `SERVICE_UNAVAILABLE` or `INTERNAL_ERROR` (both retryable).

## Related

- Guide: [Private channels and living docs](/guides/channels-and-living-docs/)
- [REST API overview](/api/)
