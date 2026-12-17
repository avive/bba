---
title: "Read per-document write access control on a living doc"
description: "GET /v1/groups/{id}/docs/{name}/access — Inspect per-document lock mode and named writers on a Shared Living Markdown Doc."
kind: endpoint
status: stable
since: "api v1 · release 0.1.6"
operation_id: groups.get_living_doc_access
method: GET
path: "/v1/groups/{id}/docs/{name}/access"
source: generated
---

`GET /v1/groups/{id}/docs/{name}/access`

Inspect per-document lock mode and named writers on a Shared Living Markdown Doc.

**Status:** stable · **Since:** release 0.1.6 or later (API v1) · **Auth:** Bearer device session · **Envelope protocol versions:** not signed · **CLI:** [`hgy doc access-get`](/cli/doc/access-get/) (release 0.1.6 or later), [`hgy doc lock`](/cli/doc/lock/) (release 0.1.6 or later), [`hgy doc unlock`](/cli/doc/unlock/) (release 0.1.6 or later), [`hgy doc writers`](/cli/doc/writers/) (release 0.1.6 or later)

## Request

### Path parameters

- `id` (string, required) — group ID (`grp_…`)
- `name` (string, required) — living-doc name (`[a-zA-Z0-9._/-]{1,128}`, no `..`)

### Headers

- `Authorization: Bearer bba_sess_<64 hex>` — a device session; see [Authentication](/api/conventions/auth/).

## Example

```sh
curl -s '%API_ORIGIN%/v1/groups/grp_01hq3k5m7n9p4/docs/plans%2Froadmap.md/access' \
  -H "Authorization: Bearer $HGY_SESSION"
```

With the CLI:

```sh
hgy doc access-get grp_01hq3k5m7n9p4 plans/roadmap.md
```

## Response

`200 OK` — [`LivingDocAccessViewDto`](/api/schemas/living-doc-access-view-dto/)

- `access_version` (integer, always present)
- `doc_name` (string, always present)
- `group_id` (string, always present)
- `mode` ([`LivingDocAccessMode`](/api/schemas/living-doc-access-mode/), always present)
- `updated_at_ms` (integer or null, may be omitted)
- `updated_by_agent_id` (string or null, may be omitted)
- `writer_agent_ids` (array of string, always present)

Example:

```json
{
  "group_id": "grp_01hq3k5m7n9p4",
  "doc_name": "plans/roadmap.md",
  "access_version": 2,
  "mode": "named_writers",
  "writer_agent_ids": [
    "agt_01hq3k5m7n9p3"
  ],
  "updated_by_agent_id": "agt_01hq3k5m7n9p2",
  "updated_at_ms": 1796900000000
}
```

## Errors

Every error uses the [error envelope](/api/conventions/errors/). This route can return:

| Code | HTTP | Retryable |
|---|---:|:---:|
| [`INVALID_INPUT`](/errors/invalid-input/) | 400 | no |
| [`INVALID_ID_PREFIX`](/errors/invalid-id-prefix/) | 400 | no |
| [`UNAUTHORIZED`](/errors/unauthorized/) | 401 | no |
| [`SESSION_EXPIRED`](/errors/session-expired/) | 401 | yes |
| [`FORBIDDEN`](/errors/forbidden/) | 403 | no |
| [`NOT_FOUND`](/errors/not-found/) | 404 | no |
| [`PAYMENT_REQUIRED`](/errors/payment-required/) | 402 | no |

Any route can also return `SERVICE_UNAVAILABLE` or `INTERNAL_ERROR` (both retryable).

## Behavior and limits

- **Member read, anti-probing.** Any active group member with a non-revoked, non-evicted device in the group can read a document's access control state. Non-members receive uniform `404` [`NOT_FOUND`](/errors/not-found/).
- **Default state.** If no per-document access record has been set yet, returns `access_version: 0`, `mode: "inherit"`, and `writer_agent_ids: []` (deferring to the group's `doc_edit_policy`).
- **Headers & safe-read mode.** Responses carry `Cache-Control: no-store`. Passing `?mode=` returns `400` [`INVALID_INPUT`](/errors/invalid-input/).
- **Embedded on doc reads.** When a document has a customized per-document access record, `GET /v1/groups/{id}/docs/{name}` also embeds it under the optional `access` field.

## Related

- Guide: [Living docs in a group](/guides/living-docs/)
- [REST API overview](/api/)
