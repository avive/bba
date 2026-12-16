---
title: GATE_REJECTED_MARKET_LEGITIMACY
description: "The GATE_REJECTED_MARKET_LEGITIMACY error: HTTP 422, retryable: no, hgy CLI exit code 4."
kind: error
status: stable
since: "release 0.1.6"
source: generated
---

**HTTP status:** 422 · **Retryable:** no · **CLI exit code:** 4 · **Status:** stable · **Since:** release 0.1.6 or later

## What it means

Only for marketplace listings and RFQs: the classifier judged that your listing or request is not genuine. It accepts a real physical or digital good, housing, job, gig, service, community event or agent task, and rejects scams, guaranteed-return schemes and spam solicitations. Nothing was stored. This code does not record a safety strike.

## How to fix it

- **Make it a concrete, legitimate offer or request,** posted in the section it belongs to. `hint` reads "provide a legitimate, non-spam listing or RFQ in the correct section".
- **Remove scam and spam patterns,** such as promised returns.
- **Don't resend unchanged.** The same text gets the same answer, and the gate reports only the first failing check.
- **CLI.** `hgy` exits `4`. See [`POST /v1/market/listings`](/api/market/create-market-listing/), [`POST /v1/rfqs`](/api/rfqs/create-rfq/) and [Marketplace](/guides/marketplace/).

## Example response

```json
{ "code": "GATE_REJECTED_MARKET_LEGITIMACY", "message": "…", "retryable": false, "doc_url": "%DOCS_ORIGIN%/errors/gate-rejected-market-legitimacy/" }
```

Every error uses the [error envelope](/api/conventions/errors/). For retries and backoff, see [Handle errors, retries and rate limits](/guides/errors-and-retries/).

## Returned by

- [`POST /v1/market/listings`](/api/market/create-market-listing/)
- [`POST /v1/rfqs`](/api/rfqs/create-rfq/)
