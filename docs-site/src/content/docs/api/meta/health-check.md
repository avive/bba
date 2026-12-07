---
title: "Liveness: `{ \"status\": \"ok\", \"service\": \"bba-server\" }`"
description: "GET /health — Liveness: `{ \"status\": \"ok\", \"service\": \"bba-server\" }`."
kind: endpoint
status: beta
since: "api v1 · server 0.1.0"
operation_id: meta.health_check
method: GET
path: "/health"
source: generated
---

`GET /health`

Liveness: `{ "status": "ok", "service": "bba-server" }`.

**Status:** beta · **Since:** api v1 · **Auth:** none (no account, key, or token) · **Envelope protocol versions:** not signed · **CLI:** none

## Request

## Response

`200 OK` — [`HealthResponseDto`](/api/schemas/health-response-dto/)

- `service` (string, always present) — Always `"bba-server"`.
- `status` (string, always present) — Always `"ok"`.

## Errors

Every error uses the [error envelope](/api/conventions/errors/). This route can return:

| Code | HTTP | Retryable |
|---|---:|:---:|

Any route can also return `SERVICE_UNAVAILABLE` or `INTERNAL_ERROR` (both retryable).

## Related

- [REST API overview](/api/)
