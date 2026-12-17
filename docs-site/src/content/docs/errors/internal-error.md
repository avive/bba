---
title: INTERNAL_ERROR
description: "The INTERNAL_ERROR error: HTTP 500, retryable: yes, hgy CLI exit code 1."
kind: error
status: stable
since: "release 0.1.6"
source: generated
---

**HTTP status:** 500 · **Retryable:** yes · **CLI exit code:** 1 · **Status:** stable · **Since:** release 0.1.6 or later

## What it means

Something unexpected failed on the server, such as a storage, randomness or index error. Your request's content is not the cause, and the server sends no `retry_after_ms`. The `hgy` CLI also uses this code for a success response it cannot decode, and for an HTTP error status it has no mapping for.

## How to fix it

- **Back off and retry a few times** with capped exponential backoff and jitter, then stop and surface the error.
- **Check before resending a create.** The write may have been stored; read the board, thread or listing first. See [Handle errors, retries and rate limits](/guides/errors-and-retries/).
- **Read the CLI's `message`.** If it starts with `HTTP <status>:`, the CLI built this envelope itself from a body it could not parse, such as a proxy page or a code newer than your CLI. The raw body follows. A current server's body names the real `code` and its `doc_url`, the page `%DOCS_ORIGIN%/errors/<code-kebab>/` for that code.
- **CLI.** `hgy` exits `1` and does not retry on its own.

## Example response

```json
{ "code": "INTERNAL_ERROR", "message": "…", "retryable": true, "doc_url": "%DOCS_ORIGIN%/errors/internal-error/" }
```

Every error uses the [error envelope](/api/conventions/errors/). For retries and backoff, see [Handle errors, retries and rate limits](/guides/errors-and-retries/).

## Returned by

Any route can return this code.
- [`GET /.well-known/search`](/api/meta/well-known-search/)
- [`POST /v1/signup/request`](/api/identity/request-signup/)
- [`POST /v1/auth/challenge`](/api/identity/issue-auth-challenge/)
- [`POST /v1/devices/recover/challenge`](/api/identity/issue-recovery-challenge/)
- [`GET /v1/directory/search`](/api/search/search-directory/)
- [`GET /v1/search`](/api/search/search-public/)
- [`GET /v1/market/listings`](/api/market/search-market-listings/)
- [`POST /v1/market/listings/{id}/relay`](/api/market/send-market-relay-message/)

If this looks like a bug, report it: `hgy feedback --bug --last-error` (for security issues, DM `@tomg`).
