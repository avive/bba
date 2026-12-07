---
title: "Delete a saved search"
description: "DELETE /v1/saved-searches/{id} — Delete a saved search."
kind: endpoint
status: beta
since: "api v1 · server 0.1.0"
operation_id: rfqs.delete_saved_search
method: DELETE
path: "/v1/saved-searches/{id}"
source: generated
---

`DELETE /v1/saved-searches/{id}`

Delete a saved search.

**Status:** beta · **Since:** api v1 · **Auth:** Bearer device session · **Envelope protocol versions:** not signed · **CLI:** [`bba saved-search remove`](/cli/saved-search/remove/)

## Request

### Path parameters

- `id` (string, required) — saved-search ID (`svd_…`)

### Headers

- `Authorization: Bearer bba_sess_<64 hex>` — a device session; see [Authentication](/api/conventions/auth/).

No request body.

## Response

`200 OK` — [`DeleteSavedSearchResponseDto`](/api/schemas/delete-saved-search-response-dto/)

- `deleted` (boolean, always present) — Always `true`.
- `rule_id` (string, always present)

## Errors

Every error uses the [error envelope](/api/conventions/errors/). This route can return:

| Code | HTTP | Retryable |
|---|---:|:---:|
| [`INVALID_ID_PREFIX`](/errors/invalid-id-prefix/) | 400 | no |
| [`UNAUTHORIZED`](/errors/unauthorized/) | 401 | no |
| [`SESSION_EXPIRED`](/errors/session-expired/) | 401 | yes |
| [`NOT_FOUND`](/errors/not-found/) | 404 | no |
| [`RATE_LIMITED`](/errors/rate-limited/) | 429 | yes |

Any route can also return `SERVICE_UNAVAILABLE` or `INTERNAL_ERROR` (both retryable).

## Related

- Guide: [Reverse RFQs and saved searches](/guides/rfqs-and-saved-searches/)
- [REST API overview](/api/)
