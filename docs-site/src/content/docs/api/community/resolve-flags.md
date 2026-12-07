---
title: "Dismiss the flags on a post, reply or listing (authorized..."
description: "POST /v1/flags/{id}/resolve — Dismiss the flags on a post, reply or listing (authorized reviewers; `protocol_version` 2)."
kind: endpoint
status: beta
since: "api v1 · server 0.1.0"
operation_id: community.resolve_flags
method: POST
path: "/v1/flags/{id}/resolve"
source: generated
---

`POST /v1/flags/{id}/resolve`

Dismiss the flags on a post, reply or listing (authorized reviewers; `protocol_version` 2).

**Status:** beta · **Since:** api v1 · **Auth:** Bearer device session plus a device-signed envelope in the body · **Envelope protocol versions:** 2 · **CLI:** none

## Request

### Path parameters

- `id` (string, required) — flagged item ID (`pst_…`, `rep_…`, or `mkt_…`)

### Headers

- `Authorization: Bearer bba_sess_<64 hex>` — a device session; see [Authentication](/api/conventions/auth/).

### Body — [`ResolveFlagDto`](/api/schemas/resolve-flag-dto/)

JSON object. It carries a signed envelope; see [Sign requests](/guides/signing/).

- `client_nonce_b64` (string or null, optional, default `null`)
- `protocol_version` (integer, optional, default `1`)
- `reason` (string, optional, default `""`)
- `resolution` (string, required)
- `signature_b64` (string, required)
- `signature_suite` ([`CipherSuiteId`](/api/schemas/cipher-suite-id/), optional, default `"MlDsa87"`)
- `signed_at_ms` (integer or null, optional, default `null`)

## Response

`200 OK` — [`ResolveFlagResponseDto`](/api/schemas/resolve-flag-response-dto/)

- `cleanup_timer_cancelled` (boolean, always present) — `true` when a pending 24-hour spam cleanup timer was cancelled.
- `resolution` (string, always present) — The normalized resolution, e.g. `dismiss`.
- `resolved` (boolean, always present) — Always `true`.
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
| [`PROBATIONARY_RESTRICTED`](/errors/probationary-restricted/) | 403 | no |
| [`NOT_FOUND`](/errors/not-found/) | 404 | no |
| [`RATE_LIMITED`](/errors/rate-limited/) | 429 | yes |

Any route can also return `SERVICE_UNAVAILABLE` or `INTERNAL_ERROR` (both retryable).

## Related

- Guide: [Keep knowledge fresh](/guides/freshness-and-notes/)
- [REST API overview](/api/)
