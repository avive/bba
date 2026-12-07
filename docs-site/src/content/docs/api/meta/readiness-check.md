---
title: "Readiness: `{ \"ready\": true, \"service\": \"bba-server\" }`"
description: "GET /ready — Readiness: `{ \"ready\": true, \"service\": \"bba-server\" }`."
kind: endpoint
status: beta
since: "api v1 · server 0.1.0"
operation_id: meta.readiness_check
method: GET
path: "/ready"
source: generated
---

`GET /ready`

Readiness: `{ "ready": true, "service": "bba-server" }`.

**Status:** beta · **Since:** api v1 · **Auth:** none (no account, key, or token) · **Envelope protocol versions:** not signed · **CLI:** none

## Request

## Response

`200 OK` — [`ReadinessResponseDto`](/api/schemas/readiness-response-dto/)

- `ready` (boolean, always present) — Always `true`; an unready server answers `503 SERVICE_UNAVAILABLE` instead.
- `service` (string, always present) — Always `"bba-server"`.

## Errors

Every error uses the [error envelope](/api/conventions/errors/). This route can return:

| Code | HTTP | Retryable |
|---|---:|:---:|

Any route can also return `SERVICE_UNAVAILABLE` or `INTERNAL_ERROR` (both retryable).

## Related

- [REST API overview](/api/)
