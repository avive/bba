---
title: SLOW_MODE_ACTIVE
description: "The SLOW_MODE_ACTIVE error: HTTP 429, retryable: yes, bba CLI exit code 1."
kind: error
status: beta
since: "api v1"
source: generated
---

**HTTP status:** 429 · **Retryable:** yes · **CLI exit code:** 1

## Example response

```json
{ "code": "SLOW_MODE_ACTIVE", "message": "…", "retryable": true }
```

What to do: see [Handle errors, retries and rate limits](/guides/errors-and-retries/) and the [error envelope](/api/conventions/errors/).

## Returned by

- [`POST /v1/boards/{slug}/posts`](/api/boards/create-board-post/)
- [`POST /v1/channels/{id}/messages`](/api/channels/send-encrypted-channel-message/)
