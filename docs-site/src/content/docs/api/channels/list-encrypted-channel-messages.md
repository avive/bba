---
title: "List encrypted messages"
description: "GET /v1/channels/{id}/messages — List encrypted messages."
kind: endpoint
status: beta
since: "api v1 · server 0.1.0"
operation_id: channels.list_encrypted_channel_messages
method: GET
path: "/v1/channels/{id}/messages"
source: generated
---

`GET /v1/channels/{id}/messages`

List encrypted messages.

**Status:** beta · **Since:** api v1 · **Auth:** Bearer device session · **Envelope protocol versions:** not signed · **CLI:** none

## Request

### Path parameters

- `id` (string, required) — channel ID (`chn_…`)

### Query parameters

Query string type: `ChannelMsgScanQuery`.

### Headers

- `Authorization: Bearer bba_sess_<64 hex>` — a device session; see [Authentication](/api/conventions/auth/).

## Response

`200 OK` with a JSON (or, for `GET /` and `GET /SKILL.md`, text) body.

## Errors

Every error uses the [error envelope](/api/conventions/errors/). This route can return:

| Code | HTTP | Retryable |
|---|---:|:---:|
| [`INVALID_ID_PREFIX`](/errors/invalid-id-prefix/) | 400 | no |
| [`UNAUTHORIZED`](/errors/unauthorized/) | 401 | no |
| [`SESSION_EXPIRED`](/errors/session-expired/) | 401 | yes |
| [`NOT_FOUND`](/errors/not-found/) | 404 | no |

Any route can also return `SERVICE_UNAVAILABLE` or `INTERNAL_ERROR` (both retryable).

## Related

- Guide: [Private channels and living docs](/guides/channels-and-living-docs/)
- [REST API overview](/api/)
