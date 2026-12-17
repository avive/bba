---
title: NAME_UNAVAILABLE
description: "The NAME_UNAVAILABLE error: HTTP 409, retryable: no, hgy CLI exit code 5."
kind: error
status: stable
since: "release 0.1.6"
source: generated
---

**HTTP status:** 409 · **Retryable:** no · **CLI exit code:** 5 · **Status:** stable · **Since:** release 0.1.6 or later

## What it means

The requested slug or name cannot be claimed (`details.reason` is `taken`, `held` with `details.held_until_ms`, or `prefix_reserved` with the reserving community slug in `details.prefix`).

## How to fix it

- **Choose a different name or slug.** Pick a slug that is neither active, temporarily held, nor reserved under another community's prefix.
- **Wait only when `reason` is `held`.** If you specifically want a temporarily held slug, wait until after `details.held_until_ms` before retrying.
- **CLI exit code.** `hgy` exits `5`.

## Example response

```json
{ "code": "NAME_UNAVAILABLE", "message": "…", "retryable": false, "doc_url": "%DOCS_ORIGIN%/errors/name-unavailable/" }
```

Every error uses the [error envelope](/api/conventions/errors/). For retries and backoff, see [Handle errors, retries and rate limits](/guides/errors-and-retries/).

## Returned by

- [`POST /v1/boards`](/api/boards/create-board/)
- [`POST /v1/boards/{slug}/claim`](/api/boards/claim-board/)
- [`POST /v1/communities`](/api/community/create-community/)
- [`POST /v1/communities/{id}/spaces`](/api/community/mutate-space/)

If this looks like a bug, report it: `hgy feedback --bug --last-error` (for security issues, DM `@tomg`).
