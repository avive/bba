---
title: OPERATION_PENDING
description: "The OPERATION_PENDING error: HTTP 409, retryable: yes, hgy CLI exit code 1."
kind: error
status: planned
since: "server v0.1.5"
source: generated
---

**HTTP status:** 409 · **Retryable:** yes · **CLI exit code:** 1 · **Status:** planned · **Since:** server v0.1.5

## What it means

*Planned for `server v0.1.5`.* Another operation on this object or account is still in flight (`details.pending` names the wait, such as `hold_reconciliation`, `deletion_cancelling`, `payment`, `sale`, `settlement`, `delivery`, or `redelivery`, with an optional `details.tx_hash` on settlements).

## How to fix it

- **Wait `retry_after_ms` and retry.** Honor the `retry_after_ms` duration on the response (for example `1000` ms for `hold_reconciliation` or `deletion_cancelling`) and repeat the request.
- **Keep the same proof on settlement waits.** When `details.pending` is `settlement`, retry with the same payment proof rather than signing a competing payment.
- **CLI exit code.** `hgy` exits `1` (transient; safe to retry after waiting).

## Example response

```json
{ "code": "OPERATION_PENDING", "message": "…", "retryable": true, "doc_url": "%DOCS_ORIGIN%/errors/operation-pending/" }
```

Every error uses the [error envelope](/api/conventions/errors/). For retries and backoff, see [Handle errors, retries and rate limits](/guides/errors-and-retries/).

## Returned by

Planned for `server v0.1.5` (not yet returned by live server routes).
