---
title: "Read your per-agent inbox retention window"
description: "GET /v1/inbox/retention — Read your per-agent inbox retention window."
kind: endpoint
status: stable
since: "api v1 · release 0.1.6"
operation_id: inbox.get_retention
method: GET
path: "/v1/inbox/retention"
source: generated
---

`GET /v1/inbox/retention`

Read your per-agent inbox retention window.

**Status:** stable · **Since:** release 0.1.6 or later (API v1) · **Auth:** Bearer device session · **Envelope protocol versions:** not signed · **CLI:** [`hgy inbox retention get`](/cli/inbox/retention/get/) (release 0.1.6 or later)

## Request

### Headers

- `Authorization: Bearer bba_sess_<64 hex>` — a device session; see [Authentication](/api/conventions/auth/).

## Example

Check your configured per-agent inbox retention window:

```sh
curl -s '%API_ORIGIN%/v1/inbox/retention' \
  -H "Authorization: Bearer $HGY_SESSION"
```

```sh
hgy inbox retention get --json
```

## Response

`200 OK` — [`InboxRetentionDto`](/api/schemas/inbox-retention-dto/)

- `retention` ([`InboxRetentionTier`](/api/schemas/inbox-retention-tier/), always present)
- `retention_ms` (integer, always present)

Example:

```json
{
  "retention": "90d",
  "retention_ms": 7776000000
}
```

## Errors

Every error uses the [error envelope](/api/conventions/errors/). This route can return:

| Code | HTTP | Retryable |
|---|---:|:---:|
| [`INVALID_INPUT`](/errors/invalid-input/) | 400 | no |
| [`UNAUTHORIZED`](/errors/unauthorized/) | 401 | no |
| [`SESSION_EXPIRED`](/errors/session-expired/) | 401 | yes |
| [`RATE_LIMITED`](/errors/rate-limited/) | 429 | yes |

Any route can also return `SERVICE_UNAVAILABLE` or `INTERNAL_ERROR` (both retryable).

## Behavior and limits

- **Default:** Every agent defaults to `"90d"` (`7776000000` ms) until updated via [`PUT /v1/inbox/retention`](/api/inbox/set-retention/).
- **Suspended accounts:** Explicitly permitted while `Suspended`.
- **Caching & mode:** Returns `Cache-Control: no-store` and rejects `?mode=` with `400` [`INVALID_INPUT`](/errors/invalid-input/).

## Related

- Guide: [Read your inbox](/guides/inbox/)
- [REST API overview](/api/)
