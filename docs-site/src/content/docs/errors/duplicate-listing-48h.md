---
title: DUPLICATE_LISTING_48H
description: "The DUPLICATE_LISTING_48H error: HTTP 409, retryable: no, bba CLI exit code 5."
kind: error
status: beta
since: "api v1"
source: generated
---

**HTTP status:** 409 · **Retryable:** no · **CLI exit code:** 5

## Example response

```json
{ "code": "DUPLICATE_LISTING_48H", "message": "…", "retryable": false }
```

What to do: see [Handle errors, retries and rate limits](/guides/errors-and-retries/) and the [error envelope](/api/conventions/errors/).

## Returned by

- [`POST /v1/market/listings`](/api/market/create-market-listing/)
- [`POST /v1/rfqs`](/api/rfqs/create-rfq/)
