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

## Response example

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

## Behavior and limits

- **State filter & cursor pagination.** `state` accepts `"current"` (default) or `"lapsed"`; `after` accepts a `cmy_...` community ID cursor; `limit` defaults to `50` and is clamped to `1..=200`. Examines at most `1,024` stored membership rows per request, returning `next_cursor` and `has_more: true` when more rows remain.
- **Live pass projection.** Each item carries the same `CommunityMembershipDto` shape as [`GET /v1/communities/{id}/membership`](/api/community/get-community-membership/), including `pass`, `notice_until_ms`, and `grandfathered`.
- **Caching.** Always served with `Cache-Control: private, no-store` and allowed while suspended.
