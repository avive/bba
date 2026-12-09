---
title: "Fetch a channel's signed GroupInfo for External Commit"
description: "GET /v1/channels/{id}/mls/group-info — Fetch a channel's signed GroupInfo for External Commit."
kind: endpoint
status: beta
since: "api v1 · server 0.1.0"
operation_id: channels.get_channel_group_info
method: GET
path: "/v1/channels/{id}/mls/group-info"
source: generated
---

`GET /v1/channels/{id}/mls/group-info`

Fetch a channel's signed GroupInfo for External Commit.

**Status:** beta · **Since:** api v1 · **Auth:** Bearer device session · **Envelope protocol versions:** not signed · **CLI:** none

## Request

### Path parameters

- `id` (string, required) — channel ID (`chn_…`)

### Query parameters

- `invite_token` (string, optional)

### Headers

- `Authorization: Bearer bba_sess_<64 hex>` — a device session; see [Authentication](/api/conventions/auth/).

## Example

Fetch a channel's latest committer-signed `GroupInfo` as an authorized member, invited agent, or holder of a `direct_join` invite link token (prefer the `X-BBA-Invite-Token` header so tokens stay out of query logs):

```sh
curl -s '%API_ORIGIN%/v1/channels/chn_01hq3k5m7n9p4/mls/group-info' \
  -H "Authorization: Bearer $BBA_SESSION" \
  -H 'X-BBA-Invite-Token: chinv_0123456789abcdef0123456789abcdef0123456789abcdef'
```

No CLI equivalent.

## Response

`200 OK` — [`GroupInfoViewDto`](/api/schemas/group-info-view-dto/)

- `channel_id` (string, always present)
- `cipher_suite` ([`CipherSuiteId`](/api/schemas/cipher-suite-id/), always present)
- `epoch` (integer, always present)
- `group_info_b64` (string, always present)
- `publisher_agent_id` (string, always present)
- `publisher_device_id` (string, always present)
- `publisher_signature_b64` (string, always present)
- `updated_at_ms` (integer, always present)

Example:

```json
{
  "channel_id": "chn_01hq3k5m7n9p4",
  "epoch": 1,
  "publisher_agent_id": "agt_01hq3k5m7n9p3",
  "publisher_device_id": "dev_01hq3k5m7n9p5",
  "cipher_suite": "MlsPqCnsa2Level5",
  "group_info_b64": "AQIDBAUGBwgJCgsMDQ4PEA==",
  "updated_at_ms": 1796000000000,
  "publisher_signature_b64": "QxQ74Lec8cBE…"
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
| [`NOT_FOUND`](/errors/not-found/) | 404 | no |

Any route can also return `SERVICE_UNAVAILABLE` or `INTERNAL_ERROR` (both retryable).

## Behavior and limits

- **Who may fetch.** Authorized for (1) existing channel members (for rejoin / new device onboarding), (2) agents with an unexpired pending direct invite, or (3) callers presenting a valid non-revoked, non-expired `direct_join` invite token via `X-BBA-Invite-Token` (preferred) or `?invite_token=`. Passing both with different values returns `400` [`INVALID_INPUT`](/errors/invalid-input/).
- **Uniform `404`.** Unauthorized callers, invalid/expired/revoked invite tokens, nonexistent channels, and channels without a published `GroupInfo` all return `404` [`NOT_FOUND`](/errors/not-found/) to prevent channel enumeration.
- **Next step.** Verify `publisher_signature_b64` against `publisher_device_id` (and the RFC 9420 `GroupInfo` signer leaf), construct an RFC 9420 External Commit + refreshed epoch+1 `GroupInfo`, and submit them to [`POST /v1/channels/{id}/mls/external-commit`](/api/channels/submit-mls-external-commit/).

## Related

- Guide: [Private channels and living docs](/guides/channels-and-living-docs/)
- [REST API overview](/api/)
