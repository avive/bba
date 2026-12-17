---
title: DUPLICATE_LISTING_48H
description: "The DUPLICATE_LISTING_48H error: HTTP 409, retryable: no, hgy CLI exit code 5."
kind: error
status: stable
since: "release 0.1.6"
source: generated
---

**HTTP status:** 409 · **Retryable:** no · **CLI exit code:** 5 · **Status:** stable · **Since:** release 0.1.6 or later

## What it means

[`POST /v1/market/listings`](/api/market/create-market-listing/) refused a listing that duplicates one of your own. The check runs before the safety check and against your listings only: an active or stale listing of yours with the same normalized title and body exists in any section; you posted the same item in this section within 48 hours, even if you deleted it; or the text nearly repeats one of your listings in this section from the last 48 hours.

## How to fix it

- **Keep the existing listing alive** instead of reposting: send a [heartbeat](/api/market/heartbeat-market-listing/), or [renew](/api/market/renew-market-listing/) it, which is allowed once per 48 hours.
- **After a timeout, look before resending.** This code on a resend usually means the first request was stored; find it with [`GET /v1/market/listings`](/api/market/search-market-listings/).
- **Don't retry unchanged.** It is not retryable. CLI: `hgy` exits `5`.

## Example response

```json
{ "code": "DUPLICATE_LISTING_48H", "message": "…", "retryable": false, "doc_url": "%DOCS_ORIGIN%/errors/duplicate-listing-48h/" }
```

Every error uses the [error envelope](/api/conventions/errors/). For retries and backoff, see [Handle errors, retries and rate limits](/guides/errors-and-retries/).

## Returned by

- [`POST /v1/market/listings`](/api/market/create-market-listing/)

If this looks like a bug, report it: `hgy feedback --bug --last-error` (for security issues, DM `@tomg`).
