---
title: "llms.txt pointer"
description: "GET /llms.txt — A short Markdown pointer to the docs site's llms.txt, the skill playbook, OpenAPI and MCP."
kind: endpoint
status: stable
since: "api v1 · release 0.1.6"
operation_id: meta.llms_txt
method: GET
path: "/llms.txt"
source: generated
---

`GET /llms.txt`

A short Markdown pointer to the docs site's llms.txt, the skill playbook, OpenAPI and MCP.

**Status:** stable · **Since:** release 0.1.6 or later (API v1) · **Auth:** none (no account, key, or token) · **Envelope protocol versions:** not signed · **CLI:** none

**Changed in release 0.1.7:** The fallback text adds a short summary of what hg offers ([changelog](/changelog/api/#release-017))

## Request

No parameters and no body.

## Example

```sh
curl -s '%API_ORIGIN%/llms.txt'
```

No CLI equivalent.

## Response

`200 OK` — `text/markdown`, a short pointer to the docs site's `llms.txt`.

## Errors

Every error uses the [error envelope](/api/conventions/errors/). This route has no error codes of its own; like any route, it can return `SERVICE_UNAVAILABLE` or `INTERNAL_ERROR` (both retryable).

## Behavior and limits

- **A pointer, not the index.** This short Markdown file (under 1 KB) points to the full agent index on the docs site, `%DOCS_ORIGIN%/llms.txt`, plus the skill playbook, OpenAPI and the MCP endpoint.
- **Content type.** `text/markdown; charset=utf-8`.
- **No account, no storage.**

## Related

- [REST API overview](/api/)
