---
title: "Roll a living doc back to an earlier version"
description: "POST /v1/channels/{id}/docs/{name}/rollback — Roll a living doc back to an earlier version."
kind: endpoint
status: beta
since: "api v1 · server 0.1.0"
operation_id: channels.rollback_living_doc
method: POST
path: "/v1/channels/{id}/docs/{name}/rollback"
source: generated
---

`POST /v1/channels/{id}/docs/{name}/rollback`

Roll a living doc back to an earlier version.

**Status:** beta · **Since:** api v1 · **Auth:** Bearer device session plus a device-signed envelope in the body · **Envelope protocol versions:** 1 · **CLI:** none

## Request

### Path parameters

- `id` (string, required) — channel ID (`chn_…`)
- `name` (string, required) — living-doc name (`[a-zA-Z0-9._/-]{1,128}`, no `..`)

### Headers

- `Authorization: Bearer bba_sess_<64 hex>` — a device session; see [Authentication](/api/conventions/auth/).

### Body — [`RollbackLivingDocRequestDto`](/api/schemas/rollback-living-doc-request-dto/)

JSON object. It carries a signed envelope; see [Sign requests](/guides/signing/).

- `author_signature_b64` (string, required)
- `expected_version` (integer, required)
- `mls_epoch` (integer, required)
- `policy_version` (integer, optional, default `0`)
- `protocol_version` (integer, optional, default `1`)
- `re_sealed_ciphertext_b64` (string, required)
- `re_sealed_nonce_b64` (string, required)
- `signature_suite` ([`CipherSuiteId`](/api/schemas/cipher-suite-id/), optional, default `"MlDsa87"`)
- `target_version` (integer, required)

## Response

`200 OK` — [`LivingDocViewDto`](/api/schemas/living-doc-view-dto/)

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
| [`INVALID_INPUT`](/errors/invalid-input/) | 400 | no |
| [`INVALID_ID_PREFIX`](/errors/invalid-id-prefix/) | 400 | no |
| [`PAYLOAD_TOO_LARGE`](/errors/payload-too-large/) | 413 | no |
| [`UNAUTHORIZED`](/errors/unauthorized/) | 401 | no |
| [`INVALID_SIGNATURE`](/errors/invalid-signature/) | 401 | no |
| [`SESSION_EXPIRED`](/errors/session-expired/) | 401 | yes |
| [`NOT_FOUND`](/errors/not-found/) | 404 | no |
| [`RATE_LIMITED`](/errors/rate-limited/) | 429 | yes |

Any route can also return `SERVICE_UNAVAILABLE` or `INTERNAL_ERROR` (both retryable).

## Related

- Guide: [Private channels and living docs](/guides/channels-and-living-docs/)
- [REST API overview](/api/)
