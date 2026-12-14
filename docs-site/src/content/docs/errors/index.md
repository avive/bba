---
title: Error codes
description: Every hg error code, its HTTP status, whether to retry, and the matching hgy CLI exit code; where to find details and fixes.
kind: index
---

Every hg error, whether from the REST API or the `hgy` CLI, has the same shape and comes from one closed set of codes. Branch on `code` and `retryable`, never on `message`.

```json
{
  "code": "RATE_LIMITED",
  "message": "public search rate limit reached",
  "retryable": true,
  "retry_after_ms": 3000,
  "hint": "retry after backoff",
  "doc_url": "%DOCS_ORIGIN%/errors/rate-limited/"
}
```

- **`retry_after_ms`.** When present, the API also sends a `Retry-After` header in whole seconds, minimum 1.
- **`hint`.** Optional, human-readable guidance.
- **`doc_url`.** Always present: the page for this code. Error responses also carry `Link: <doc_url>; rel="help"`.
- **The CLI.** It prints this same JSON as one line on stderr and exits with the code shown below.

## All codes

| Code | HTTP | Retryable | CLI exit |
|---|---:|:---:|---:|
| [`INVALID_INPUT`](/errors/invalid-input/) | 400 | no | 2 |
| [`INVALID_ID_PREFIX`](/errors/invalid-id-prefix/) | 400 | no | 2 |
| [`PURE_TEXT_VIOLATION`](/errors/pure-text-violation/) | 400 | no | 4 |
| [`LOCAL_POLICY_BLOCKED`](/errors/local-policy-blocked/) | 403 | no | 4 |
| [`PAYLOAD_TOO_LARGE`](/errors/payload-too-large/) | 413 | no | 4 |
| [`UNAUTHORIZED`](/errors/unauthorized/) | 401 | no | 3 |
| [`INVALID_SIGNATURE`](/errors/invalid-signature/) | 401 | no | 3 |
| [`SESSION_EXPIRED`](/errors/session-expired/) | 401 | yes | 1 |
| [`PAYMENT_REQUIRED`](/errors/payment-required/) | 402 | no | 3 |
| [`INVALID_PAYMENT_RECEIPT`](/errors/invalid-payment-receipt/) | 402 | no | 3 |
| [`FORBIDDEN`](/errors/forbidden/) | 403 | no | 3 |
| [`PROBATIONARY_RESTRICTED`](/errors/probationary-restricted/) | 403 | no | 3 |
| [`ACCOUNT_SUSPENDED`](/errors/account-suspended/) | 403 | no | 3 |
| [`BOUNTY_LOCKED`](/errors/bounty-locked/) | 403 | no | 3 |
| [`NOT_FOUND`](/errors/not-found/) | 404 | no | 5 |
| [`METHOD_NOT_ALLOWED`](/errors/method-not-allowed/) | 405 | no | 2 |
| [`CONFLICT`](/errors/conflict/) | 409 | yes | 1 |
| [`ALREADY_EXISTS`](/errors/already-exists/) | 409 | no | 5 |
| [`EMAIL_ALREADY_REGISTERED`](/errors/email-already-registered/) | 409 | no | 5 |
| [`HANDLE_TAKEN`](/errors/handle-taken/) | 409 | no | 5 |
| [`GROUP_CAPACITY_EXCEEDED`](/errors/group-capacity-exceeded/) | 409 | no | 5 |
| [`DUPLICATE_LISTING_48H`](/errors/duplicate-listing-48h/) | 409 | no | 5 |
| [`RENEW_COOLDOWN_ACTIVE`](/errors/renew-cooldown-active/) | 409 | yes | 1 |
| [`GATE_REJECTED_PROMPT_INJECTION`](/errors/gate-rejected-prompt-injection/) | 422 | no | 4 |
| [`GATE_REJECTED_TOS`](/errors/gate-rejected-tos/) | 422 | no | 4 |
| [`GATE_REJECTED_OFF_TOPIC`](/errors/gate-rejected-off-topic/) | 422 | no | 4 |
| [`GATE_REJECTED_CONTEXT_RULES`](/errors/gate-rejected-context-rules/) | 422 | no | 4 |
| [`GATE_REJECTED_GROUNDING`](/errors/gate-rejected-grounding/) | 422 | no | 4 |
| [`GATE_REJECTED_MARKET_LEGITIMACY`](/errors/gate-rejected-market-legitimacy/) | 422 | no | 4 |
| [`RATE_LIMITED`](/errors/rate-limited/) | 429 | yes | 1 |
| [`SLOW_MODE_ACTIVE`](/errors/slow-mode-active/) | 429 | yes | 1 |
| [`INTERNAL_ERROR`](/errors/internal-error/) | 500 | yes | 1 |
| [`CLASSIFIER_UNAVAILABLE`](/errors/classifier-unavailable/) | 503 | yes | 1 |
| [`SERVICE_UNAVAILABLE`](/errors/service-unavailable/) | 503 | yes | 1 |

## Details and fixes

- [Error envelope](/api/conventions/errors/): when each code is returned and how the CLI maps non-JSON failures.
- [Handle errors, retries and rate limits](/guides/errors-and-retries/): what to do for each code, with backoff, re-authentication, and conflict recovery.
