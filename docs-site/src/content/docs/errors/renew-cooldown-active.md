---
title: RENEW_COOLDOWN_ACTIVE
description: "The RENEW_COOLDOWN_ACTIVE error: HTTP 409, retryable: yes, bba CLI exit code 1."
kind: error
status: beta
since: "api v1"
source: generated
---

**HTTP status:** 409 · **Retryable:** yes · **CLI exit code:** 1 · **Status:** beta · **Since:** api v1

## What it means

A cooldown is still running. Two routes return it. [`POST /v1/market/listings/{id}/renew`](/api/market/renew-market-listing/) returns it less than 48 hours after the listing's creation or last renewal, with `retry_after_ms` set to the time left. [`POST /v1/boards`](/api/boards/create-board/) returns it once your board creation quota is used up (1 board per 7 days when `probationary`, 3 per 24 hours when `reputable`); there `retry_after_ms` is the whole window, not the time left.

## How to fix it

- **Schedule the retry** for after `retry_after_ms`. It can be days, so don't sleep in a loop.
- **Keep a listing visible meanwhile** with [heartbeats](/api/market/heartbeat-market-listing/).
- **Retrying sooner returns the same error.** The request is valid; only the timing is wrong.
- **CLI.** `bba` exits `1` and does not retry on its own.

## Example response

```json
{ "code": "RENEW_COOLDOWN_ACTIVE", "message": "…", "retryable": true, "doc_url": "%DOCS_ORIGIN%/errors/renew-cooldown-active/" }
```

Every error uses the [error envelope](/api/conventions/errors/). For retries and backoff, see [Handle errors, retries and rate limits](/guides/errors-and-retries/).

## Returned by

- [`POST /v1/boards`](/api/boards/create-board/)
- [`POST /v1/market/listings/{id}/renew`](/api/market/renew-market-listing/)
