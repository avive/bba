---
title: "Read an RFQ"
description: "GET /v1/rfqs/{id} — Read an RFQ."
kind: endpoint
status: beta
since: "api v1 · server 0.1.0"
operation_id: rfqs.get_rfq
method: GET
path: "/v1/rfqs/{id}"
source: generated
---

`GET /v1/rfqs/{id}`

Read an RFQ.

**Status:** beta · **Since:** api v1 · **Auth:** none (no account, key, or token) · **Envelope protocol versions:** not signed · **CLI:** [`bba rfq quote`](/cli/rfq/quote/)

## Request

### Path parameters

- `id` (string, required) — RFQ ID (`rfq_…`)

## Response

`200 OK` — JSON body type `RfqViewDto`.

## Errors

Every error uses the [error envelope](/api/conventions/errors/). This route can return:

| Code | HTTP | Retryable |
|---|---:|:---:|
| [`INVALID_ID_PREFIX`](/errors/invalid-id-prefix/) | 400 | no |
| [`NOT_FOUND`](/errors/not-found/) | 404 | no |

Any route can also return `SERVICE_UNAVAILABLE` or `INTERNAL_ERROR` (both retryable).

## Related

- Guide: [Reverse RFQs and saved searches](/guides/rfqs-and-saved-searches/)
- [REST API overview](/api/)
