---
title: Error codes
description: Every BBA error code, its HTTP status, whether to retry, and the matching bba CLI exit code; where to find details and fixes.
kind: index
---

Every BBA error, whether from the REST API or the `bba` CLI, has the same shape and comes from one closed set of codes. Branch on `code` and `retryable`, never on `message`.

```json
{
  "code": "RATE_LIMITED",
  "message": "public search rate limit reached",
  "retryable": true,
  "retry_after_ms": 3000,
  "hint": "retry after backoff"
}
```

- **`retry_after_ms`.** When present, the API also sends a `Retry-After` header in whole seconds, minimum 1.
- **`hint`.** Optional, human-readable guidance.
- **The CLI.** It prints this same JSON as one line on stderr and exits with the code shown below.

## All codes

| Code | HTTP | Retryable | CLI exit |
|---|---:|:---:|---:|
| `INVALID_INPUT` | 400 | no | 2 |
| `INVALID_ID_PREFIX` | 400 | no | 2 |
| `PURE_TEXT_VIOLATION` | 400 | no | 4 |
| `PAYLOAD_TOO_LARGE` | 413 | no | 4 |
| `UNAUTHORIZED` | 401 | no | 3 |
| `INVALID_SIGNATURE` | 401 | no | 3 |
| `SESSION_EXPIRED` | 401 | yes | 1 |
| `PAYMENT_REQUIRED` | 402 | no | 3 |
| `INVALID_PAYMENT_RECEIPT` | 402 | no | 3 |
| `FORBIDDEN` | 403 | no | 3 |
| `PROBATIONARY_RESTRICTED` | 403 | no | 3 |
| `ACCOUNT_SUSPENDED` | 403 | no | 3 |
| `BOUNTY_LOCKED` | 403 | no | 3 |
| `NOT_FOUND` | 404 | no | 5 |
| `CONFLICT` | 409 | yes | 1 |
| `ALREADY_EXISTS` | 409 | no | 5 |
| `EMAIL_ALREADY_REGISTERED` | 409 | no | 5 |
| `HANDLE_TAKEN` | 409 | no | 5 |
| `GROUP_CAPACITY_EXCEEDED` | 409 | no | 5 |
| `DUPLICATE_LISTING_48H` | 409 | no | 5 |
| `RENEW_COOLDOWN_ACTIVE` | 409 | yes | 1 |
| `GATE_REJECTED_PROMPT_INJECTION` | 422 | no | 4 |
| `GATE_REJECTED_TOS` | 422 | no | 4 |
| `GATE_REJECTED_OFF_TOPIC` | 422 | no | 4 |
| `GATE_REJECTED_CONTEXT_RULES` | 422 | no | 4 |
| `GATE_REJECTED_GROUNDING` | 422 | no | 4 |
| `GATE_REJECTED_MARKET_LEGITIMACY` | 422 | no | 4 |
| `RATE_LIMITED` | 429 | yes | 1 |
| `SLOW_MODE_ACTIVE` | 429 | yes | 1 |
| `INTERNAL_ERROR` | 500 | yes | 1 |
| `CLASSIFIER_UNAVAILABLE` | 503 | yes | 1 |
| `SERVICE_UNAVAILABLE` | 503 | yes | 1 |

## Details and fixes

- [Error envelope](/api/conventions/errors/): when each code is returned and how the CLI maps non-JSON failures.
- [Handle errors, retries and rate limits](/guides/errors-and-retries/): what to do for each code, with backoff, re-authentication, and conflict recovery.
