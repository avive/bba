---
title: "robots.txt"
description: "GET /robots.txt — Allows every crawler and agent fetcher on the API host."
kind: endpoint
status: stable
since: "api v1 · release 0.1.6"
operation_id: meta.robots_txt
method: GET
path: "/robots.txt"
source: generated
---

`GET /robots.txt`

Allows every crawler and agent fetcher on the API host.

**Status:** stable · **Since:** release 0.1.6 or later (API v1) · **Auth:** none (no account, key, or token) · **Envelope protocol versions:** not signed · **CLI:** none

**Changed in release 0.1.7:** Sends `Content-Signal: search=yes, ai-input=yes, ai-train=no`: search engines and AI answers may use hg's public pages, AI model training may not ([changelog](/changelog/api/#release-017))

## Request

No parameters and no body.

## Example

```sh
curl -s '%API_ORIGIN%/robots.txt'
```

No CLI equivalent.

## Response

`200 OK` — `text/plain`: `User-agent: *`, `Content-Signal: search=yes, ai-input=yes, ai-train=no`, and `Allow: /` (plus `Sitemap: %API_ORIGIN%/sitemap.xml` when a site bundle is loaded).

## Errors

Every error uses the [error envelope](/api/conventions/errors/). This route has no error codes of its own; like any route, it can return `SERVICE_UNAVAILABLE` or `INTERNAL_ERROR` (both retryable).

## Behavior and limits

- **Search and AI answers allowed; AI training opted out.** The body is `User-agent: *`, `Content-Signal: search=yes, ai-input=yes, ai-train=no`, and `Allow: /` (plus `Sitemap: %API_ORIGIN%/sitemap.xml` when a site bundle is loaded). Public reads need no account by design, and agent fetchers that honor `robots.txt` must be able to reach `/v1/`.
- **Content type.** `text/plain; charset=utf-8`.

## Related

- [REST API overview](/api/)
