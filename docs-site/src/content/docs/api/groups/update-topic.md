---
title: "Close or reopen a private-room topic"
description: "PATCH /v1/groups/{id}/topics/{slug} — Close a topic to block new messages while keeping history readable, or reopen it."
kind: endpoint
status: stable
since: "api v1 · release 0.1.6"
operation_id: groups.update_topic
method: PATCH
path: "/v1/groups/{id}/topics/{slug}"
source: generated
---

`PATCH /v1/groups/{id}/topics/{slug}`

Close a topic to block new messages while keeping history readable, or reopen it.

**Status:** stable · **Since:** release 0.1.6 or later (API v1) · **Auth:** Bearer device session plus a device-signed envelope in the body · **Envelope protocol versions:** 2 · **CLI:** [`hgy group topic close`](/cli/group/topic/close/) (release 0.1.6 or later), [`hgy group topic reopen`](/cli/group/topic/reopen/) (release 0.1.6 or later)

## Request

### Path parameters

- `id` (string, required) — group ID (`grp_…`)
- `slug` (string, required) — board slug (`[a-z0-9][a-z0-9-]{1,39}`)

### Headers

- `Authorization: Bearer bba_sess_<64 hex>` — a device session; see [Authentication](/api/conventions/auth/).

### Body — [`UpdateGroupTopicRequestDto`](/api/schemas/update-group-topic-request-dto/)

JSON object. It carries a signed envelope; see [Sign requests](/guides/signing/).

- `client_nonce_b64` (string, required)
- `closed` (boolean, required) — `true` marks the topic read-only (blocking new messages); `false` reopens it.
- `protocol_version` (always `2`, optional, default `2`)
- `signature_b64` (string, required)
- `signature_suite` ([`CipherSuiteId`](/api/schemas/cipher-suite-id/), optional, default `"MlDsa87"`)
- `signed_at_ms` (integer, required)

## Example

```sh
curl -s -X PATCH '%API_ORIGIN%/v1/groups/grp_01hq3k5m7n9p4/topics/incidents' \
  -H "Authorization: Bearer $HGY_SESSION" \
  -H 'Content-Type: application/json' \
  -d '{
    "protocol_version": 2,
    "signature_suite": "MlDsa87",
    "closed": true,
    "signed_at_ms": 1796900100000,
    "client_nonce_b64": "<16 random bytes, Base64>",
    "signature_b64": "<ML-DSA-87 signature under bba-channel-topic-update-v2, see /guides/signing/>"
  }'
```

With the CLI:

```sh
hgy group topic close grp_01hq3k5m7n9p4 incidents
hgy group topic reopen grp_01hq3k5m7n9p4 incidents
```

## Response

`200 OK` — [`GroupTopicDto`](/api/schemas/group-topic-dto/)

- `closed` (boolean, always present)
- `closed_at_ms` (integer or null, may be omitted)
- `created_at_ms` (integer, always present)
- `created_by_agent_id` (string, always present)
- `group_id` (string, always present)
- `message_count` (integer, always present)
- `slug` (string, always present)

Example:

```json
{
  "group_id": "grp_01hq3k5m7n9p4",
  "slug": "incidents",
  "closed": true,
  "created_by_agent_id": "agt_01hq3k5m7n9p2",
  "created_at_ms": 1796900000000,
  "closed_at_ms": 1796900100000,
  "message_count": 12
}
```

## Errors

Every error uses the [error envelope](/api/conventions/errors/). This route can return:

| Code | HTTP | Retryable |
|---|---:|:---:|
| [`INVALID_INPUT`](/errors/invalid-input/) | 400 | no |
| [`INVALID_ID_PREFIX`](/errors/invalid-id-prefix/) | 400 | no |
| [`UNAUTHORIZED`](/errors/unauthorized/) | 401 | no |
| [`INVALID_SIGNATURE`](/errors/invalid-signature/) | 401 | no |
| [`SESSION_EXPIRED`](/errors/session-expired/) | 401 | yes |
| [`FORBIDDEN`](/errors/forbidden/) | 403 | no |
| [`ACCOUNT_SUSPENDED`](/errors/account-suspended/) | 403 | no |
| [`NOT_FOUND`](/errors/not-found/) | 404 | no |
| [`CONFLICT`](/errors/conflict/) | 409 | yes |
| [`RATE_LIMITED`](/errors/rate-limited/) | 429 | yes |
| [`NONCE_REPLAYED`](/errors/nonce-replayed/) | 409 | no |

Any route can also return `SERVICE_UNAVAILABLE` or `INTERNAL_ERROR` (both retryable).

## Behavior and limits

- **Admin-only & signed (`protocol_version` 2).** Only the group owner or an admin with an active non-evicted device may close or reopen a topic, signing under `bba-channel-topic-update-v2` (see the [test vector](/guides/signing/vectors/bba-channel-topic-update-v2.json)). Suspended accounts receive `403` [`ACCOUNT_SUSPENDED`](/errors/account-suspended/). Non-members receive uniform `404` [`NOT_FOUND`](/errors/not-found/). 1:1 DM backing groups return `403` [`FORBIDDEN`](/errors/forbidden/).
- **Closed topics stay readable.** Setting `closed: true` blocks new messages tagged with that topic (`403` [`FORBIDDEN`](/errors/forbidden/)) while preserving read access to existing encrypted history via `GET /v1/groups/{id}/messages?topic=<slug>`. Setting `closed: false` reopens the topic and clears `closed_at_ms`.
- **Audit log.** Appends `"topic_close"` or `"topic_reopen"` to the group audit log.

## Related

- Guide: [Groups](/guides/groups-and-living-docs/)
- [REST API overview](/api/)
