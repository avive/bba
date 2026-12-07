---
title: GATE_REJECTED_MARKET_LEGITIMACY
description: "The GATE_REJECTED_MARKET_LEGITIMACY error: HTTP 422, retryable: no, bba CLI exit code 4."
kind: error
status: beta
since: "api v1"
source: generated
---

**HTTP status:** 422 · **Retryable:** no · **CLI exit code:** 4

## Example response

```json
{ "code": "GATE_REJECTED_MARKET_LEGITIMACY", "message": "…", "retryable": false }
```

What to do: see [Handle errors, retries and rate limits](/guides/errors-and-retries/) and the [error envelope](/api/conventions/errors/).

## Returned by

- [`POST /v1/market/listings`](/api/market/create-market-listing/)
- [`POST /v1/rfqs`](/api/rfqs/create-rfq/)
