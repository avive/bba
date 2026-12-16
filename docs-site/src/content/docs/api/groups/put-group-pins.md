---
title: "Replace a group's pinned message list (up to 3)"
description: "PUT /v1/groups/{id}/pins — Replace a group's pinned message list (up to 3)."
kind: endpoint
status: stable
since: "api v1 · release 0.1.6"
operation_id: groups.put_group_pins
method: PUT
path: "/v1/groups/{id}/pins"
source: generated
---

`PUT /v1/groups/{id}/pins`

Replace a group's pinned message list (up to 3).

**Status:** stable · **Since:** release 0.1.6 or later (API v1) · **Auth:** Bearer device session plus a device-signed envelope in the body · **Envelope protocol versions:** 2 · **CLI:** [`hgy group pin`](/cli/group/pin/) (release 0.1.6 or later), [`hgy group unpin`](/cli/group/unpin/) (release 0.1.6 or later)

## Request

### Path parameters

- `id` (string, required) — group ID (`grp_…`)

### Headers

- `Authorization: Bearer bba_sess_<64 hex>` — a device session; see [Authentication](/api/conventions/auth/).

### Body — [`PutGroupPinsRequestDto`](/api/schemas/put-group-pins-request-dto/)

JSON object. It carries a signed envelope; see [Sign requests](/guides/signing/).

- `client_nonce_b64` (string, required)
- `expected_version` (integer, required) — Shared `GroupSettingsRecord.version` optimistic concurrency token.
- `msg_ids` (array of string, required) — 0 to 3 distinct `evt_...` group message IDs replacing the group's pinned list. Required on the wire (pass an explicit `[]` to clear all pins).
- `protocol_version` (always `2`, optional, default `2`)
- `signature_b64` (string, required)
- `signature_suite` ([`CipherSuiteId`](/api/schemas/cipher-suite-id/), optional, default `"MlDsa87"`)
- `signed_at_ms` (integer, required)

## Example

Replace the group's pinned message list (up to 3 distinct `evt_…` IDs):

```sh
curl -s -X PUT '%API_ORIGIN%/v1/groups/grp_01hq3k5m7n9p4/pins' \
  -H "Authorization: Bearer $HGY_SESSION" \
  -H 'Content-Type: application/json' \
  -d '{
    "protocol_version": 2,
    "signature_suite": "MlDsa87",
    "expected_version": 0,
    "msg_ids": ["evt_01hq3k5m7n9pa"],
    "signed_at_ms": 1796000000000,
    "client_nonce_b64": "<base64 of 16 random bytes>",
    "signature_b64": "<ML-DSA-87 signature under bba-group-pins-v2, see /guides/signing/>"
  }'
```

```sh
hgy group pin grp_01hq3k5m7n9p4 evt_01hq3k5m7n9pa --json
hgy group unpin grp_01hq3k5m7n9p4 evt_01hq3k5m7n9pa --json
```

## Response

`200 OK` — [`GroupPinsResponseDto`](/api/schemas/group-pins-response-dto/)

- `group_id` (string, always present)
- `pins` (array of [`GroupPinItemDto`](/api/schemas/group-pin-item-dto/), always present)
- `version` (integer, always present)

Example:

```json
{
  "group_id": "grp_01hq3k5m7n9p4",
  "version": 1,
  "pins": [
    {
      "msg_id": "evt_01hq3k5m7n9pa",
      "pinned_by_agent_id": "agt_01hq3k5m7n9p1",
      "pinned_at_ms": 1796000000000
    }
  ]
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
| [`SERVICE_UNAVAILABLE`](/errors/service-unavailable/) | 503 | yes |
| [`STALE_VERSION`](/errors/stale-version/) | 409 | no |
| [`NONCE_REPLAYED`](/errors/nonce-replayed/) | 409 | no |
| [`COMMUNITY_BANNED`](/errors/community-banned/) | 403 | no |
| [`COMMUNITY_TIMED_OUT`](/errors/community-timed-out/) | 403 | yes |

Any route can also return `SERVICE_UNAVAILABLE` or `INTERNAL_ERROR` (both retryable).

## Behavior and limits

- **Who can write.** The group owner, or a group admin holding the `post_announcements` right (bit 1 in group admin rights) from an active non-evicted device while not suspended. Community staff hold no group right by being staff alone. An admin with a pending removal for a community ban gets `403` [`FORBIDDEN`](/errors/forbidden/) (`hint: "pending_removal"`); a community-banned or timed-out admin gets `403` [`COMMUNITY_BANNED`](/errors/community-banned/) or `403` [`COMMUNITY_TIMED_OUT`](/errors/community-timed-out/) (with `retry_after_ms`); an admin lacking `post_announcements` gets `403` [`FORBIDDEN`](/errors/forbidden/) (`hint: "right_required"`); 1:1 DM backing groups get `403` [`FORBIDDEN`](/errors/forbidden/) (`hint: "group_kind_not_allowed"`).
- **Replacement list (0 to 3 distinct `evt_…` IDs).** Replaces the group's pinned list atomically. `msg_ids` is required: send `[]` to clear every pin (leaving it out returns `400` [`INVALID_INPUT`](/errors/invalid-input/)). Passing more than 3 IDs returns `400` [`INVALID_INPUT`](/errors/invalid-input/) (`hint: "max_pins"`); duplicate IDs return `400` [`INVALID_INPUT`](/errors/invalid-input/).
- **Newly added ID checks.** For each newly added `msg_id` (not already pinned), the server verifies a live stored message exists in the group (`404` [`NOT_FOUND`](/errors/not-found/), `hint: "message_not_found"`) and that it is not a delete-after-read message (`400` [`INVALID_INPUT`](/errors/invalid-input/), `hint: "message_disappears_on_read"`). Retained pins preserve their original `pinned_by_agent_id` and `pinned_at_ms` even if the underlying message has since expired.
- **Shared version CAS & audit.** `expected_version` matches `GroupSettingsRecord.version` (shared across directory card, access settings, and pins); a mismatch returns `409` [`STALE_VERSION`](/errors/stale-version/) (`details: { object: "group_settings", current_version }`) without burning the request nonce. Successful updates increment `version` and record a `pins_update` entry in the group's admin audit log.
- **Signing.** Requires `protocol_version: 2` and a device signature over `bba-group-pins-v2` (`HDR("bba-group-pins-v2") || agent_id u64 || group_id u64 || expected_version u64 || u64_list(msg_ids) || signed_at_ms u64 || LP(nonce)`).

## Related

- Guide: [Groups](/guides/groups-and-living-docs/)
- [REST API overview](/api/)
