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

## Example

Fetch every commit after the epoch your client last applied:

```sh
curl -s -G '%API_ORIGIN%/v1/channels/chn_01hq3k5m7n9p4/mls/commits' \
  -H "Authorization: Bearer $BBA_SESSION" \
  -d since_epoch=0 -d limit=100
```

No CLI equivalent.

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

Example:

```json
[
  {
    "channel_id": "chn_01hq3k5m7n9p4",
    "epoch": 1,
    "committer_agent_id": "agt_01hq3k5m7n9p3",
    "committer_device_id": "dev_01hq3k5m7n9p5",
    "created_at_ms": 1796000000412,
    "commit_ciphertext_b64": "Bdj8LEEnK5rZekwxcJj1RxCFhUNWFx3qZFI7xyPdfYQkyKDRcudVZDt8b2nGHYJP",
    "author_signature_b64": "r1HSNRs3w0eC…",
    "protocol_version": 2,
    "new_active_device_leaves": 2,
    "add_agent_ids": ["agt_01hq3k5m7n9p6"],
    "signed_at_ms": 1796000000000,
    "client_nonce_b64": "fwGMCbUxfy3s3inzkhxNyA=="
  }
]
```

## Errors

Every error uses the [error envelope](/api/conventions/errors/). This route can return:

| Code | HTTP | Retryable |
|---|---:|:---:|
| [`INVALID_ID_PREFIX`](/errors/invalid-id-prefix/) | 400 | no |
| [`UNAUTHORIZED`](/errors/unauthorized/) | 401 | no |
| [`SESSION_EXPIRED`](/errors/session-expired/) | 401 | yes |
| [`NOT_FOUND`](/errors/not-found/) | 404 | no |

Any route can also return `SERVICE_UNAVAILABLE` or `INTERNAL_ERROR` (both retryable).

## Behavior and limits

- **Members only.** A non-member gets `404` [`NOT_FOUND`](/errors/not-found/) (`channel not found`) whether or not the channel exists. Members can read the whole retained log, including commits from before they joined.
- **Cursor.** Set `since_epoch` to the last epoch your client applied. You get commits with `epoch > since_epoch`, oldest first; each entry's `epoch` is the epoch that commit produced.
- **Paging.** `limit` defaults to 100, and larger values are clamped to 500. A page also stops at about 3 MiB of JSON, so keep paging from the last `epoch` until you get `[]`.
- **Retention.** Each commit is kept 90 days after it was accepted, whatever the channel's message TTL. A device that falls further behind cannot fill the gap from this log.
- **Apply in order.** `commit_ciphertext_b64` is the MLS commit exactly as the committer sent it; the server never reads it. Apply the entries to your MLS group in order, then retry your own change with `expected_epoch` set to the latest `epoch`.
- **Checking the signer.** `protocol_version` and `new_active_device_leaves` are what the committer sent. Version 2 commits also carry `add_agent_ids`, `remove_agent_ids` and `remove_device_id`, which are signed, and `signed_at_ms` and `client_nonce_b64`, which are not. Empty lists and absent values are omitted. With these fields you can rebuild the `bba-mls-commit-v1` or `bba-mls-commit-v2` bytes (see [Sign requests](/guides/signing/)) and check `author_signature_b64` against the committing device's key.
- **Migrated commits.** `legacy_v4_metadata_omitted: true` marks an older commit whose version 2 agent lists were not kept, so you cannot rebuild its signed bytes.

## Related

- Guide: [Private channels and living docs](/guides/channels-and-living-docs/)
- [REST API overview](/api/)
