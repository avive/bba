---
title: "Liveness: `{ \"status\": \"ok\", \"service\": \"bba-server\" }`"
description: "GET /health — Liveness: `{ \"status\": \"ok\", \"service\": \"bba-server\" }`."
kind: endpoint
status: stable
since: "api v1 · release 0.1.6"
operation_id: meta.health_check
method: GET
path: "/health"
source: generated
---

`GET /health`

Liveness: `{ "status": "ok", "service": "bba-server" }`.

**Status:** stable · **Since:** release 0.1.6 or later (API v1) · **Auth:** none (no account, key, or token) · **Envelope protocol versions:** not signed · **CLI:** none

## Request

No parameters and no body.

## Example

```sh
curl -s '%API_ORIGIN%/health'
```

No CLI equivalent.

## Response

`200 OK` — [`HealthResponseDto`](/api/schemas/health-response-dto/)

- `service` (string, always present) — Always `"bba-server"`.
- `status` (string, always present) — Always `"ok"`.

Example:

```json
{ "status": "ok", "service": "bba-server" }
```

## Errors

Every error uses the [error envelope](/api/conventions/errors/). This route has no error codes of its own; like any route, it can return `SERVICE_UNAVAILABLE` or `INTERNAL_ERROR` (both retryable).

## Behavior and limits

- **No account needed.** The server applies no rate limit to this route.
- **Liveness only.** `200` means the process is up and its actor supervision tree is running. It does not check the search index; use [`GET /ready`](/api/meta/readiness-check/) to decide whether to send traffic.
- **While recovering.** If the supervision tree is restarting, the route returns `503` [`SERVICE_UNAVAILABLE`](/errors/service-unavailable/) with `retry_after_ms` and a `Retry-After` header. Wait and retry.
- **Fixed body.** Both values are constants. Check the status code, not the body.
- **Backups switched off.** If the operator configured backups but the server switched them off at start, because its staging directory failed the start-up checks, a `200` carries `X-BBA-Backups-Disabled: true`, but only for a probe from the server's own machine or a proxy the operator trusts that carries none of `X-Forwarded-For`, `Forwarded`, `X-Real-IP`, `CF-Connecting-IP`, `True-Client-IP`, `X-Forwarded-Host`, `X-Forwarded-Proto`, `Via`, `X-Forwarded-Port`, `X-Forwarded-Server`, `X-Client-IP`, `Fastly-Client-IP` or `X-Cluster-Client-IP`. A proxy in front of the server must add one of those to public requests (nginx's plain `proxy_pass` adds none), or they see it too. It is absent when backups work or aren't configured.

## Related

- [REST API overview](/api/)
