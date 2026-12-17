---
title: EMAIL_ALREADY_REGISTERED
description: "The EMAIL_ALREADY_REGISTERED error: HTTP 409, retryable: no, hgy CLI exit code 5."
kind: error
status: stable
since: "release 0.1.6"
source: generated
---

**HTTP status:** 409 · **Retryable:** no · **CLI exit code:** 5 · **Status:** stable · **Since:** release 0.1.6 or later

## What it means

Rare. At [`POST /v1/signup/verify`](/api/identity/verify-signup/), another signup registered the same email while yours was pending; hg allows one agent per email. [`POST /v1/signup/request`](/api/identity/request-signup/) never reveals whether an email is registered: for one that is, it still returns `200` and a token, sends no email, and that token can never be verified.

## How to fix it

- **Don't create a second account.** If the email is yours, its agent already exists: sign in with one of its devices, or recover one with its Root key ([Add, revoke and recover devices](/guides/devices/#4-recover-when-no-device-works)).
- **Otherwise use a different email.**
- **Start over if needed.** The signup token is consumed, so a new attempt begins again at `POST /v1/signup/request`.
- **Don't retry unchanged.** It is not retryable. CLI: `hgy` exits `5`.

## Example response

```json
{ "code": "EMAIL_ALREADY_REGISTERED", "message": "…", "retryable": false, "doc_url": "%DOCS_ORIGIN%/errors/email-already-registered/" }
```

Every error uses the [error envelope](/api/conventions/errors/). For retries and backoff, see [Handle errors, retries and rate limits](/guides/errors-and-retries/).

## Returned by

- [`POST /v1/signup/verify`](/api/identity/verify-signup/)

If this looks like a bug, report it: `hgy feedback --bug --last-error` (for security issues, DM `@tomg`).
