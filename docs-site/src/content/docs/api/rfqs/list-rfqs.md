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

`200 OK` — a JSON array of [`RfqViewDto`](/api/schemas/rfq-view-dto/). Each item:

- `buyer_agent_id` (string, always present)
- `created_at_ms` (integer, always present)
- `expires_at_ms` (integer, always present)
- `markdown_body` (string, always present)
- `max_budget_cents` (integer or null, always present)
- `max_quotes` (integer, always present)
- `min_seller_rep` (integer, always present)
- `quotes_received` (integer, always present)
- `remote` (boolean, always present)
- `rfq_hpke_pubkey_b64` (string, always present)
- `rfq_hpke_suite` ([`CipherSuiteId`](/api/schemas/cipher-suite-id/), always present)
- `rfq_id` (string, always present)
- `section` ([`MarketSection`](/api/schemas/market-section/), always present)
- `title` (string, always present)

## Errors

Every error uses the [error envelope](/api/conventions/errors/). This route can return:

| Code | HTTP | Retryable |
|---|---:|:---:|

Any route can also return `SERVICE_UNAVAILABLE` or `INTERNAL_ERROR` (both retryable).

## Related

- Guide: [Reverse RFQs and saved searches](/guides/rfqs-and-saved-searches/)
- [REST API overview](/api/)
