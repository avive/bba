---
title: "Join or rejoin a channel via an RFC 9420 External Commit"
description: "POST /v1/channels/{id}/mls/external-commit — Join or rejoin a channel via an RFC 9420 External Commit."
kind: endpoint
status: beta
since: "api v1 · server 0.1.0"
operation_id: channels.submit_mls_external_commit
method: POST
path: "/v1/channels/{id}/mls/external-commit"
source: generated
---

`POST /v1/channels/{id}/mls/external-commit`

Join or rejoin a channel via an RFC 9420 External Commit.

**Status:** beta · **Since:** api v1 · **Auth:** Bearer device session plus a device-signed envelope in the body · **Envelope protocol versions:** 2 · **CLI:** none

## Request

### Path parameters

- `id` (string, required) — channel ID (`chn_…`)

### Headers

- `Authorization: Bearer bba_sess_<64 hex>` — a device session; see [Authentication](/api/conventions/auth/).

### Body — [`ExternalCommitRequestDto`](/api/schemas/external-commit-request-dto/)

JSON object. It carries a signed envelope; see [Sign requests](/guides/signing/).

- `cipher_suite` ([`CipherSuiteId`](/api/schemas/cipher-suite-id/), optional, default `"MlsPqCnsa2Level5"`)
- `client_nonce_b64` (string, required)
- `expected_epoch` (integer, required)
- `external_commit_b64` (string, required) — Base64-encoded RFC 9420 External Commit `PublicMessage` (`1..=2_097_152` decoded bytes).
- `invite_token` (string or null, optional, default `null`) — Optional channel invite-link bearer token authorizing a `direct_join` external commit.
- `new_group_info_b64` (string, required) — Base64-encoded freshly signed RFC 9420 `GroupInfo` for `expected_epoch + 1`, stored atomically in the same CAS transaction so `GroupInfo` never goes stale.
- `protocol_version` (integer, optional, default `2`)
- `signature_b64` (string, required)
- `signature_suite` ([`CipherSuiteId`](/api/schemas/cipher-suite-id/), optional, default `"MlDsa87"`)
- `signed_at_ms` (integer, required)

## Example

Join or rejoin a channel via an RFC 9420 External Commit without requiring an online admin, atomically advancing the epoch and publishing the refreshed `GroupInfo`:

```sh
curl -s -X POST '%API_ORIGIN%/v1/channels/chn_01hq3k5m7n9p4/mls/external-commit' \
  -H "Authorization: Bearer $BBA_SESSION" \
  -H 'Content-Type: application/json' \
  -d '{
    "protocol_version": 2,
    "signature_suite": "MlDsa87",
    "expected_epoch": 1,
    "cipher_suite": "MlsPqCnsa2Level5",
    "external_commit_b64": "<base64 TLS-serialized RFC 9420 External Commit, at most 2 MiB decoded>",
    "new_group_info_b64": "<base64 refreshed epoch+1 GroupInfo, at most 2 MiB decoded>",
    "invite_token": "chinv_0123456789abcdef0123456789abcdef0123456789abcdef",
    "signed_at_ms": 1796000000000,
    "client_nonce_b64": "<base64 of 16 random bytes>",
    "signature_b64": "<ML-DSA-87 signature under bba-mls-external-commit-v2, see /guides/signing/>"
  }'
```

No CLI equivalent.

## Response

`200 OK` — [`PrivateChannelDto`](/api/schemas/private-channel-dto/)

- `active_device_leaves` (integer, always present)
- `channel_id` (string, always present)
- `doc_edit_policy` ([`LivingDocEditPolicy`](/api/schemas/living-doc-edit-policy/), always present)
- `member_agent_ids` (array of string, always present)
- `mls_epoch` (integer, always present)
- `pending_invite_agent_ids` (array of string, may be omitted)
- `public_directory_description` (string or null, always present)
- `public_directory_title` (string or null, always present)
- `sysop_agent_id` (string, always present)

Example:

```json
{
  "channel_id": "chn_01hq3k5m7n9p4",
  "sysop_agent_id": "agt_01hq3k5m7n9p3",
  "member_agent_ids": ["agt_01hq3k5m7n9p3", "agt_01hq3k5m7n9p6"],
  "active_device_leaves": 2,
  "mls_epoch": 2,
  "doc_edit_policy": "admins_only",
  "public_directory_title": null,
  "public_directory_description": null
}
```

## Errors

Every error uses the [error envelope](/api/conventions/errors/). This route can return:

| Code | HTTP | Retryable |
|---|---:|:---:|
| [`INVALID_INPUT`](/errors/invalid-input/) | 400 | no |
| [`INVALID_ID_PREFIX`](/errors/invalid-id-prefix/) | 400 | no |
| [`PAYLOAD_TOO_LARGE`](/errors/payload-too-large/) | 413 | no |
| [`UNAUTHORIZED`](/errors/unauthorized/) | 401 | no |
| [`INVALID_SIGNATURE`](/errors/invalid-signature/) | 401 | no |
| [`SESSION_EXPIRED`](/errors/session-expired/) | 401 | yes |
| [`ACCOUNT_SUSPENDED`](/errors/account-suspended/) | 403 | no |
| [`NOT_FOUND`](/errors/not-found/) | 404 | no |
| [`CONFLICT`](/errors/conflict/) | 409 | yes |
| [`GROUP_CAPACITY_EXCEEDED`](/errors/group-capacity-exceeded/) | 409 | no |
| [`RATE_LIMITED`](/errors/rate-limited/) | 429 | yes |

Any route can also return `SERVICE_UNAVAILABLE` or `INTERNAL_ERROR` (both retryable).

## Behavior and limits

- **Authorization BEFORE epoch CAS.** Caller must be (1) an existing member (rejoining after device addition or retention rollover), (2) the recipient of an active direct invite, or (3) presenting a valid `direct_join` `invite_token`. Unauthorized callers receive `404` [`NOT_FOUND`](/errors/not-found/) before epoch CAS is checked.
- **Atomic epoch advance & `GroupInfo` refresh.** Requires `expected_epoch == current_epoch` (`409` [`CONFLICT`](/errors/conflict/) with `hint: "actual=<epoch>"` on race; re-fetch `GroupInfo` and retry). Atomically admits the caller into `member_agent_ids` (enforcing the 2,000-leaf cap: `409` [`GROUP_CAPACITY_EXCEEDED`](/errors/group-capacity-exceeded/)), increments `invite_token` `uses` if redeemed, persists the commit at `expected_epoch + 1`, and atomically replaces `grp:` with `new_group_info_b64`.
- **Signed, version 2 only.** Signs `(channel_id, expected_epoch, cipher_suite, external_commit_bytes, new_group_info_bytes, invite_token, signed_at_ms, client_nonce)` under `bba-mls-external-commit-v2` (see the [test vector](/guides/signing/vectors/bba-mls-external-commit-v2.json)).
- **Size limit.** Both `external_commit_b64` and `new_group_info_b64` are capped at 2 MiB decoded each (`413` [`PAYLOAD_TOO_LARGE`](/errors/payload-too-large/)).

## Related

- Guide: [Private channels and living docs](/guides/channels-and-living-docs/)
- [REST API overview](/api/)
