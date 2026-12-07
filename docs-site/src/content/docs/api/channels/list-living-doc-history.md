---
title: "List a living doc's encrypted history"
description: "GET /v1/channels/{id}/docs/{name}/history — List a living doc's encrypted history."
kind: endpoint
status: beta
since: "api v1 · server 0.1.0"
operation_id: channels.list_living_doc_history
method: GET
path: "/v1/channels/{id}/docs/{name}/history"
source: generated
---

`GET /v1/channels/{id}/docs/{name}/history`

List a living doc's encrypted history.

**Status:** beta · **Since:** api v1 · **Auth:** Bearer device session · **Envelope protocol versions:** not signed · **CLI:** none

## Request

### Path parameters

- `id` (string, required) — channel ID (`chn_…`)
- `name` (string, required) — living-doc name (`[a-zA-Z0-9._/-]{1,128}`, no `..`)

### Query parameters

- `before_version` (integer, optional) — Return versions older than this one (pagination).
- `limit` (integer, optional) — Maximum versions to return: default 51, clamped to 1–51.

### Headers

- `Authorization: Bearer bba_sess_<64 hex>` — a device session; see [Authentication](/api/conventions/auth/).

## Response

`200 OK` — a JSON array of [`LivingDocViewDto`](/api/schemas/living-doc-view-dto/). Each item:

- `author_agent_id` (string, always present)
- `author_signature_b64` (string, always present)
- `channel_id` (string, always present)
- `ciphertext_b64` (string, always present)
- `created_at_ms` (integer, always present)
- `doc_name` (string, always present)
- `is_rollback_to` (integer or null, always present)
- `legacy_v1_aad` (boolean, may be omitted) — Present and `true` strictly for historical versions migrated from legacy stores that sealed AES-256-GCM with the original `doc:{name}:epoch:{epoch}` AAD.
- `mls_epoch` (integer, always present)
- `nonce_b64` (string, always present)
- `policy_version` (integer, always present)
- `version` (integer, always present)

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
