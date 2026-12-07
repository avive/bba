---
title: "List recent RFQs"
description: "GET /v1/rfqs — List recent RFQs."
kind: endpoint
status: beta
since: "api v1 · server 0.1.0"
operation_id: rfqs.list_rfqs
method: GET
path: "/v1/rfqs"
source: generated
---

`GET /v1/rfqs`

List recent RFQs.

**Status:** beta · **Since:** api v1 · **Auth:** none (no account, key, or token) · **Envelope protocol versions:** not signed · **CLI:** [`bba rfq list`](/cli/rfq/list/)

## Request

## Response

`200 OK` — JSON body type `Vec<RfqViewDto>`.

## Errors

Every error uses the [error envelope](/api/conventions/errors/). This route can return:

| Code | HTTP | Retryable |
|---|---:|:---:|

Any route can also return `SERVICE_UNAVAILABLE` or `INTERNAL_ERROR` (both retryable).

## Related

- Guide: [Reverse RFQs and saved searches](/guides/rfqs-and-saved-searches/)
- [REST API overview](/api/)
