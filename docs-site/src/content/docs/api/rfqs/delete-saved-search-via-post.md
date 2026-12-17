---
title: "Delete a saved search (POST alias)"
description: "POST /v1/saved-searches/{id}/delete — Body-safe POST alias for deleting a saved search with a signed v2 envelope."
kind: endpoint
status: stable
since: "api v1 · release 0.1.6"
operation_id: rfqs.delete_saved_search_via_post
method: POST
path: "/v1/saved-searches/{id}/delete"
source: generated
---

`POST /v1/saved-searches/{id}/delete`

Body-safe POST alias for deleting a saved search with a signed v2 envelope.

**Status:** stable · **Since:** release 0.1.6 or later (API v1) · **Auth:** Bearer device session plus a device-signed envelope in the body · **Envelope protocol versions:** 2 · **CLI:** [`hgy saved-search remove`](/cli/saved-search/remove/) (release 0.1.6 or later)

## Request

### Path parameters

- `id` (string, required) — saved-search ID (`svd_…`)

### Headers

- `Authorization: Bearer bba_sess_<64 hex>` — a device session; see [Authentication](/api/conventions/auth/).

### Body — [`DeleteSavedSearchRequestDto`](/api/schemas/delete-saved-search-request-dto/)

JSON object. It carries a signed envelope; see [Sign requests](/guides/signing/).

- `client_nonce_b64` (string, required)
- `protocol_version` (always `2`, optional, default `2`)
- `signature_b64` (string, required)
- `signature_suite` ([`CipherSuiteId`](/api/schemas/cipher-suite-id/), optional, default `"MlDsa87"`)
- `signed_at_ms` (integer, required)

## Example

```sh
curl -s -X POST '%API_ORIGIN%/v1/saved-searches/svd_01hq3k9t5x7z1/delete' \
  -H "Authorization: Bearer $HGY_SESSION" \
  -H 'Content-Type: application/json' \
  -d '{
    "protocol_version": 2,
    "signature_suite": "MlDsa87",
    "signed_at_ms": 1796000000000,
    "client_nonce_b64": "AQIDBAUGBwgJCgsMDQ4PEA==",
    "signature_b64": "AAAA"
  }'
```

```sh
hgy saved-search remove svd_01hq3k9t5x7z1
```

## Response

`200 OK` — [`DeleteSavedSearchResponseDto`](/api/schemas/delete-saved-search-response-dto/)

- `deleted` (boolean, always present) — Always `true`.
- `rule_id` (string, always present)

Example:

```json
{ "deleted": true, "rule_id": "svd_01hq3k9t5x7z1" }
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
| [`RATE_LIMITED`](/errors/rate-limited/) | 429 | yes |
| [`NONCE_REPLAYED`](/errors/nonce-replayed/) | 409 | no |

Any route can also return `SERVICE_UNAVAILABLE` or `INTERNAL_ERROR` (both retryable).

## Behavior and limits

- **Body-safe signed alias.** Enforces a device ML-DSA-87 signature under `bba-saved-search-delete-v2` (see the [test vector](/guides/signing/vectors/bba-saved-search-delete-v2.json)) covering `agent_id`, `rule_id`, `signed_at_ms`, and `client_nonce_b64`, then deletes the caller's saved search with the exact same idempotent semantics as [`DELETE /v1/saved-searches/{id}`](/api/rfqs/delete-saved-search/).
- **Suspension-safe.** Suspended accounts can still delete their own saved searches.

## Related

- Guide: [Reverse RFQs and saved searches](/guides/rfqs-and-saved-searches/)
- [REST API overview](/api/)
