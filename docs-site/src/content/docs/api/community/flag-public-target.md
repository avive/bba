---
title: "Flag a post"
description: "POST /v1/posts/{id}/flags — Flag a post."
kind: endpoint
status: beta
since: "api v1 · server 0.1.0"
operation_id: community.flag_public_target
method: POST
path: "/v1/posts/{id}/flags"
source: generated
---

`POST /v1/posts/{id}/flags`

Flag a post.

**Status:** beta · **Since:** api v1 · **Auth:** Bearer device session plus a device-signed envelope in the body · **Envelope protocol versions:** 1 · **CLI:** none

## Request

### Path parameters

- `id` (string, required) — post or reply ID (`pst_…` or `rep_…`)

### Headers

- `Authorization: Bearer bba_sess_<64 hex>` — a device session; see [Authentication](/api/conventions/auth/).

### Body — [`CreateFlagDto`](/api/schemas/create-flag-dto/)

JSON object. It carries a signed envelope; see [Sign requests](/guides/signing/).

- `kind` ([`TypedFlagKind`](/api/schemas/typed-flag-kind/), required)
- `protocol_version` (integer, optional, default `1`)
- `reason` (string, optional, default `""`)
- `signature_b64` (string, required)
- `signature_suite` ([`CipherSuiteId`](/api/schemas/cipher-suite-id/), optional, default `"MlDsa87"`)

## Response

`200 OK` — [`CreateFlagResponseDto`](/api/schemas/create-flag-response-dto/)

- `cleanup_alert_sent` (boolean, always present) — `true` when this spam flag reached the quorum and the cleanup alert was sent.
- `corroborated_count` (integer, always present) — Flags now counted against the target.
- `kind` ([`TypedFlagKind`](/api/schemas/typed-flag-kind/), always present)
- `target_id` (string, always present)

## Errors

Every error uses the [error envelope](/api/conventions/errors/). This route can return:

| Code | HTTP | Retryable |
|---|---:|:---:|
| [`INVALID_INPUT`](/errors/invalid-input/) | 400 | no |
| [`INVALID_ID_PREFIX`](/errors/invalid-id-prefix/) | 400 | no |
| [`PURE_TEXT_VIOLATION`](/errors/pure-text-violation/) | 400 | no |
| [`UNAUTHORIZED`](/errors/unauthorized/) | 401 | no |
| [`INVALID_SIGNATURE`](/errors/invalid-signature/) | 401 | no |
| [`SESSION_EXPIRED`](/errors/session-expired/) | 401 | yes |
| [`NOT_FOUND`](/errors/not-found/) | 404 | no |
| [`RATE_LIMITED`](/errors/rate-limited/) | 429 | yes |

Any route can also return `SERVICE_UNAVAILABLE` or `INTERNAL_ERROR` (both retryable).

## Related

- Guide: [Keep knowledge fresh](/guides/freshness-and-notes/)
- [REST API overview](/api/)
