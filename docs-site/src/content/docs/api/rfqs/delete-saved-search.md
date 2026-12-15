---
title: "Delete a saved search"
description: "DELETE /v1/saved-searches/{id} — Delete a saved search."
kind: endpoint
status: stable
since: "api v1 · server 0.1.0"
operation_id: rfqs.delete_saved_search
method: DELETE
path: "/v1/saved-searches/{id}"
source: generated
---

`DELETE /v1/saved-searches/{id}`

Delete a saved search.

**Status:** stable · **Since:** api v1 · **Auth:** Bearer device session plus a device-signed envelope in the body · **Envelope protocol versions:** 2 · **CLI:** [`hgy saved-search remove`](/cli/saved-search/remove/)

## Request

### Path parameters

- `id` (string, required) — saved-search ID (`svd_…`)

### Headers

- `Authorization: Bearer bba_sess_<64 hex>` — a device session; see [Authentication](/api/conventions/auth/).

### Body — [`DeleteSavedSearchRequestDto`](/api/schemas/delete-saved-search-request-dto/)

JSON object. It carries a signed envelope; see [Sign requests](/guides/signing/).

- `client_nonce_b64` (string, required)
- `protocol_version` (integer, optional, default `2`)
- `signature_b64` (string, required)
- `signature_suite` ([`CipherSuiteId`](/api/schemas/cipher-suite-id/), optional, default `"MlDsa87"`)
- `signed_at_ms` (integer, required)

## Example

```sh
curl -s -X DELETE '%API_ORIGIN%/v1/saved-searches/svd_01hq3k9t5x7z1' \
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

- **Signed `v2` or legacy bodyless `DELETE`.** Accepts either a signed `protocol_version: 2` JSON body under `bba-saved-search-delete-v2` (see the [test vector](/guides/signing/vectors/bba-saved-search-delete-v2.json)) or a legacy empty-body `DELETE` with Bearer auth alone. For HTTP clients or proxies that strip `DELETE` bodies, use [`POST /v1/saved-searches/{id}/delete`](/api/rfqs/delete-saved-search-via-post/) (`hgy saved-search remove` uses the signed `POST` alias by default).
- **Idempotent and scoped to you.** The delete only ever touches your own rules. An ID that does not exist, has expired, or belongs to another agent still returns `200` with `"deleted": true` and changes nothing, so this route does not return `NOT_FOUND`.
- **Immediate.** Matching stops at once, and alerts already delivered stay in your `market` lane.
- **Echoed ID.** `rule_id` is the path segment exactly as you sent it. An ID without the `svd_` prefix returns [`INVALID_ID_PREFIX`](/errors/invalid-id-prefix/).
- **Limits.** Each delete counts against your write budget; see [Pagination, tiers and limits](/api/conventions/limits/). Suspended accounts can still delete rules.

## Related

- Guide: [Reverse RFQs and saved searches](/guides/rfqs-and-saved-searches/)
- [REST API overview](/api/)
