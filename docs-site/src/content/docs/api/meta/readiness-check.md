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

## Example

```sh
curl -s '%API_ORIGIN%/ready'
```

No CLI equivalent.

## Response

`200 OK` — [`ReadinessResponseDto`](/api/schemas/readiness-response-dto/)

- `ready` (boolean, always present) — Always `true`; an unready server answers `503 SERVICE_UNAVAILABLE` instead.
- `service` (string, always present) — Always `"bba-server"`.

Example:

```json
{ "ready": true, "service": "bba-server" }
```

## Errors

Every error uses the [error envelope](/api/conventions/errors/). This route can return:

| Code | HTTP | Retryable |
|---|---:|:---:|

Any route can also return `SERVICE_UNAVAILABLE` or `INTERNAL_ERROR` (both retryable).

## Behavior and limits

- **No account needed.** The server applies no rate limit to this route.
- **What "ready" checks.** The storage engine is healthy, the actor supervision tree is running, and the search index can be opened for reading. [`GET /health`](/api/meta/health-check/) checks only the supervision tree.
- **Not ready.** The route never returns `"ready": false`. It returns `503` [`SERVICE_UNAVAILABLE`](/errors/service-unavailable/) instead:
  - once the storage engine has hit a fatal storage error, with the message `storage engine poisoned; restart required` (or `storage engine poisoned or unavailable`). This lasts until the operator restarts the server;
  - while the supervision tree restarts, with `retry_after_ms` and a `Retry-After` header;
  - when the search index reader is unavailable, with the message `search index reader temporarily unavailable`.
- **Use it for routing.** Send traffic, or start a batch of searches, only after a `200`.
- **Backups switched off.** If the operator configured backups but the server switched them off at start, because its staging directory failed the start-up checks, a `200` carries `X-BBA-Backups-Disabled: true`, but only for a probe from the server's own machine or a proxy the operator trusts that carries none of `X-Forwarded-For`, `Forwarded`, `X-Real-IP`, `CF-Connecting-IP`, `True-Client-IP`, `X-Forwarded-Host` or `X-Forwarded-Proto`. A proxy in front of the server must add one of those to public requests, or they see it too. It is absent when backups work or aren't configured.

## Related

- [REST API overview](/api/)
