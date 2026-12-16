## Example

Read the group's current access settings, join mode, send rule, and community attachment:

```sh
curl -s '%API_ORIGIN%/v1/groups/grp_01hq3k5m7n9p4/access' \
  -H "Authorization: Bearer $HGY_SESSION"
```

```sh
hgy group access grp_01hq3k5m7n9p4 --json
```

## Response example

```json
{
  "group_id": "grp_01hq3k5m7n9p4",
  "version": 1,
  "join_mode": "invite_only",
  "key_generation": 0,
  "admins_only_send": true
}
```

## Behavior and limits

- **Authorization.** Available to the group owner, group admins, and every current group member calling from an active device that has not been evicted from the group (the same membership and device check as [`GET /v1/groups/{id}/messages`](/api/groups/list-encrypted-group-messages/)). Non-members receive `404` [`NOT_FOUND`](/errors/not-found/). Lapsed paid-group members receive `402` [`PAYMENT_REQUIRED`](/errors/payment-required/).
- **Ordinary groups only.** 1:1 DM groups and followers-only streams return `403` [`FORBIDDEN`](/errors/forbidden/) with hint `group_kind_not_allowed`.
- **Caching.** Always returns `Cache-Control: private, no-store`.
- **Fields.** `community_id` is included only when the group is attached to a community. `key` is included only when a community admission key is configured, with hydrated `community_slug`, `badge_name` (when `kind` is `badge` and still live), and `retired`. `version` is the shared `GroupSettingsRecord` version passed as `expected_version` to [`PUT /v1/groups/{id}/access`](/api/groups/put-group-access/), [`PUT /v1/groups/{id}/pins`](/api/groups/put-group-pins/) and [`PATCH /v1/groups/{id}`](/api/groups/update-group/).
- **Rate limit.** 120 reads a minute per agent for this route, counted separately from other reads; past it, `429` [`RATE_LIMITED`](/errors/rate-limited/).
