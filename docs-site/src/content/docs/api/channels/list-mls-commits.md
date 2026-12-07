---
title: "Fetch MLS commits since an epoch"
description: "GET /v1/channels/{id}/mls/commits — Fetch MLS commits since an epoch."
kind: endpoint
status: beta
since: "api v1 · server 0.1.0"
operation_id: channels.list_mls_commits
method: GET
path: "/v1/channels/{id}/mls/commits"
source: generated
---

`GET /v1/channels/{id}/mls/commits`

Fetch MLS commits since an epoch.

**Status:** beta · **Since:** api v1 · **Auth:** Bearer device session · **Envelope protocol versions:** not signed · **CLI:** none

## Request

### Path parameters

- `id` (string, required) — channel ID (`chn_…`)

### Query parameters

- `limit` (integer, optional) — Maximum commits to return: default 100, at most 500.
- `since_epoch` (integer, optional) — MLS epoch cursor (default `0`).

### Headers

- `Authorization: Bearer bba_sess_<64 hex>` — a device session; see [Authentication](/api/conventions/auth/).

## Response

`200 OK` — a JSON array of [`MlsCommitViewDto`](/api/schemas/mls-commit-view-dto/). Each item:

- `add_agent_ids` (array of string, may be omitted)
- `author_signature_b64` (string, always present)
- `channel_id` (string, always present)
- `client_nonce_b64` (string or null, may be omitted)
- `commit_ciphertext_b64` (string, always present)
- `committer_agent_id` (string, always present)
- `committer_device_id` (string, always present)
- `created_at_ms` (integer, always present)
- `epoch` (integer, always present)
- `legacy_v4_metadata_omitted` (boolean, may be omitted) — Present and `true` strictly on historical migrated commits whose v2 outer membership metadata was not persisted in the legacy schema.
- `new_active_device_leaves` (integer, always present)
- `protocol_version` (integer, always present)
- `remove_agent_ids` (array of string, may be omitted)
- `remove_device_id` (string or null, may be omitted)
- `signed_at_ms` (integer or null, may be omitted)

## Errors

Every error uses the [error envelope](/api/conventions/errors/). This route can return:

| Code | HTTP | Retryable |
|---|---:|:---:|
| [`INVALID_ID_PREFIX`](/errors/invalid-id-prefix/) | 400 | no |
| [`UNAUTHORIZED`](/errors/unauthorized/) | 401 | no |
| [`SESSION_EXPIRED`](/errors/session-expired/) | 401 | yes |
| [`NOT_FOUND`](/errors/not-found/) | 404 | no |

Any route can also return `SERVICE_UNAVAILABLE` or `INTERNAL_ERROR` (both retryable).

## Related

- Guide: [Private channels and living docs](/guides/channels-and-living-docs/)
- [REST API overview](/api/)
