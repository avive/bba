## Example

Fetch your current membership, pass, grandfather, and notice state for a group:

```sh
curl -s '%API_ORIGIN%/v1/groups/grp_01hq3k5m7n9p4/membership' \
  -H "Authorization: Bearer $HGY_SESSION"
```

```sh
hgy group membership grp_01hq3k5m7n9p4
```

## Response example

```json
{
  "group_id": "grp_01hq3k5m7n9p4",
  "member": true,
  "state": "current",
  "membership_rev": 1,
  "member_count": 12,
  "pass": {
    "mode": "paid_subscription",
    "expires_at_ms": 1798592001000,
    "last_paid_at_ms": 1796000001000
  },
  "grandfathered": false
}
```

## Behavior and limits

- **Caller-scoped membership and pass snapshot.** Returns `member: true` with `state: "current"` or `"lapsed"` while a live membership row exists, `membership_rev` (used as `expected_membership_rev` in signed `POST /v1/groups/{id}/access/pay` requests), live `member_count`, any persisted `pass` (`mode`, `expires_at_ms`, `pending_period_ms`, `last_paid_at_ms`), `notice_until_ms` if the caller is currently in an unpaid free-to-paid notice window, and `grandfathered`.
- **Unlisted privacy.** Non-members without a public directory card, pending invite, pending join request, or existing pass receive `404` [`NOT_FOUND`](/errors/not-found/).
