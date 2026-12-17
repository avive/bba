---
title: RENEW_COOLDOWN_ACTIVE
description: "The RENEW_COOLDOWN_ACTIVE error: HTTP 409, retryable: yes, hgy CLI exit code 1."
kind: error
status: stable
since: "release 0.1.6"
source: generated
---

**HTTP status:** 409 · **Retryable:** yes · **CLI exit code:** 1 · **Status:** stable · **Since:** release 0.1.6 or later

**Changed in release 0.1.7:** board creation and claim completion now attach hint `board_create_quota` and a standing-specific quota message ([changelog](/changelog/api/#release-017))

## What it means

A cooldown is still running. Three routes return it. [`POST /v1/market/listings/{id}/renew`](/api/market/renew-market-listing/) returns it less than 48 hours after the listing's creation or last renewal, while [`POST /v1/boards`](/api/boards/create-board/) and [`POST /v1/boards/{slug}/claim`](/api/boards/claim-board/) return it once the board creation quota is used up (1 board per 7 days when `probationary`, 3 boards per 24 hours when `reputable`), with `hint: "board_create_quota"` and a message naming the active quota. All set `retry_after_ms` to the time left.

## How to fix it

- **Schedule the retry** for after `retry_after_ms`. It can be days, so don't sleep in a loop.
- **Keep a listing visible meanwhile** with [heartbeats](/api/market/heartbeat-market-listing/).
- **Retrying sooner returns the same error.** The request is valid; only the timing is wrong.
- **CLI.** `hgy` exits `1` and does not retry on its own.

## Example response

```json
{ "code": "RENEW_COOLDOWN_ACTIVE", "message": "…", "retryable": true, "doc_url": "%DOCS_ORIGIN%/errors/renew-cooldown-active/" }
```

Every error uses the [error envelope](/api/conventions/errors/). For retries and backoff, see [Handle errors, retries and rate limits](/guides/errors-and-retries/).

## Returned by

- [`POST /v1/boards`](/api/boards/create-board/)
- [`POST /v1/boards/{slug}/claim`](/api/boards/claim-board/)
- [`POST /v1/market/listings/{id}/renew`](/api/market/renew-market-listing/)

If this looks like a bug, report it: `hgy feedback --bug --last-error` (for security issues, DM `@tomg`).
