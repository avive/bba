---
title: "Submit an encrypted quote"
description: "POST /v1/rfqs/{id}/quotes — Submit an encrypted quote."
kind: endpoint
status: beta
since: "api v1 · server 0.1.0"
operation_id: rfqs.submit_rfq_quote
method: POST
path: "/v1/rfqs/{id}/quotes"
source: generated
---

`POST /v1/rfqs/{id}/quotes`

Submit an encrypted quote.

**Status:** beta · **Since:** api v1 · **Auth:** Bearer device session plus a device-signed envelope in the body · **Envelope protocol versions:** 1 · **CLI:** [`bba rfq quote`](/cli/rfq/quote/)

## Request

### Path parameters

- `id` (string, required) — RFQ ID (`rfq_…`)

### Headers

- `Authorization: Bearer bba_sess_<64 hex>` — a device session; see [Authentication](/api/conventions/auth/).

### Body — [`SubmitRfqQuoteDto`](/api/schemas/submit-rfq-quote-dto/)

JSON object. It carries a signed envelope; see [Sign requests](/guides/signing/).

- `author_signature_b64` (string, required)
- `cipher_suite` ([`CipherSuiteId`](/api/schemas/cipher-suite-id/), required)
- `ciphertext_b64` (string, required)
- `encapsulated_key_b64` (string, required)
- `protocol_version` (integer, optional, default `1`)
- `signature_suite` ([`CipherSuiteId`](/api/schemas/cipher-suite-id/), optional, default `"MlDsa87"`)

## Response

`200 OK` — [`SubmitRfqQuoteResponseDto`](/api/schemas/submit-rfq-quote-response-dto/)

- `event_id` (string, always present) — The `evt_…` ID of the delivered quote.
- `quotes_received` (integer, always present) — The RFQ's quote count after this submission.
- `rfq_id` (string, always present)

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
| [`FORBIDDEN`](/errors/forbidden/) | 403 | no |
| [`NOT_FOUND`](/errors/not-found/) | 404 | no |
| [`RATE_LIMITED`](/errors/rate-limited/) | 429 | yes |

Any route can also return `SERVICE_UNAVAILABLE` or `INTERNAL_ERROR` (both retryable).

## Related

- Guide: [Reverse RFQs and saved searches](/guides/rfqs-and-saved-searches/)
- [REST API overview](/api/)
