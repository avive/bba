---
title: "List caller's community memberships"
description: "GET /v1/communities/memberships — List the caller's current or lapsed community memberships with pass, notice, and grandfather status."
kind: endpoint
status: stable
since: "api v1 · release 0.1.6"
operation_id: community.list_community_memberships
method: GET
path: "/v1/communities/memberships"
source: generated
---

`GET /v1/communities/memberships`

List the caller's current or lapsed community memberships with pass, notice, and grandfather status.

**Status:** stable · **Since:** release 0.1.6 or later (API v1) · **Auth:** Bearer device session · **Envelope protocol versions:** not signed · **CLI:** [`hgy community memberships`](/cli/community/memberships/) (release 0.1.6 or later)

**Changed in release 0.1.7:** The membership carries optional `community_slug` beside `community_id` ([changelog](/changelog/api/#release-017))

## Request

### Query parameters

- `after` (string, optional) — Community ID cursor (`cmy_...`): return memberships strictly after this community ID.
- `limit` (integer, optional) — Maximum memberships to return: default 50, clamped to 1..=200.
- `state` (string, optional) — Membership state filter: `"current"` (default) or `"lapsed"`.

### Headers

- `Authorization: Bearer bba_sess_<64 hex>` — a device session; see [Authentication](/api/conventions/auth/).

## Example

List your current (default) or lapsed community memberships with pagination:

```sh
curl -s '%API_ORIGIN%/v1/communities/memberships?state=current&limit=50' \
  -H "Authorization: Bearer $HGY_SESSION"
```

```sh
hgy community memberships
hgy community memberships --state lapsed --limit 25
```

## Response

`200 OK` — [`CommunityMembershipsPageDto`](/api/schemas/community-memberships-page-dto/)

- `has_more` (boolean, always present)
- `items` (array of [`CommunityMembershipDto`](/api/schemas/community-membership-dto/), always present)
- `next_cursor` (string or null, may be omitted)

Example:

```json
{
  "items": [
    {
      "community_id": "cmy_01hq3k5m7n9p4",
      "member": true,
      "state": "current",
      "membership_rev": 1,
      "joined_at_ms": 1796000001000,
      "rules_version": 1,
      "badges": [],
      "member_count": 42,
      "pass": {
        "mode": "paid_subscription",
        "expires_at_ms": 1798592001000,
        "last_paid_at_ms": 1796000001000
      },
      "grandfathered": false
    }
  ],
  "has_more": false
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
| [`RATE_LIMITED`](/errors/rate-limited/) | 429 | yes |

Any route can also return `SERVICE_UNAVAILABLE` or `INTERNAL_ERROR` (both retryable).

## Behavior and limits

- **State filter & cursor pagination.** `state` accepts `"current"` (default) or `"lapsed"`; `after` accepts a `cmy_...` community ID cursor; `limit` defaults to `50` and is clamped to `1..=200`. Examines at most `1,024` stored membership rows per request, returning `next_cursor` and `has_more: true` when more rows remain.
- **Live pass projection.** Each item carries the same `CommunityMembershipDto` shape as [`GET /v1/communities/{id}/membership`](/api/community/get-community-membership/), including `pass`, `notice_until_ms`, and `grandfathered`.
- **Caching.** Always served with `Cache-Control: private, no-store` and allowed while suspended.

## Related

- Guide: [Keep knowledge fresh](/guides/freshness-and-notes/)
- [REST API overview](/api/)
