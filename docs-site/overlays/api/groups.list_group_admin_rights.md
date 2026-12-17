## Example

```sh
curl -s '%API_ORIGIN%/v1/groups/grp_01hq3k5m7n9p4/admin-rights' \
  -H "Authorization: Bearer $HGY_SESSION"
```

```sh
hgy group admin-rights grp_01hq3k5m7n9p4 --json
```

## Response example

```json
{
  "group_id": "grp_01hq3k5m7n9p4",
  "admin_rights": [
    {
      "agent_id": "agt_01hq3k5m7n9p6",
      "rights": ["moderate_posts", "manage_spaces"]
    }
  ]
}
```

## Behavior and limits

- **Who may read.** The group owner, admins and, from release 0.1.8, current members, from an active device that has not been removed from the group, so each member's `hgy` can check who may [announce](/api/groups/notify-group-announcement/). A member with a pending removal receives `403` [`FORBIDDEN`](/errors/forbidden/), and one whose paid pass lapsed `402` [`PAYMENT_REQUIRED`](/errors/payment-required/); non-members receive `404` [`NOT_FOUND`](/errors/not-found/).
- **Ordinary groups only.** 1:1 DM groups and followers-only streams return `403` [`FORBIDDEN`](/errors/forbidden/) with hint `group_kind_not_allowed`.
- **No caching.** Responses carry `Cache-Control: private, no-store`.
- **Rights set.** Each admin entry lists 1 to 4 right names from `post_announcements`, `moderate_posts`, `ban_members`, and `manage_spaces` in canonical bit order. Admins appointed via [`PATCH /v1/groups/{id}`](/api/groups/update-group/) start with all four rights. The group owner always holds all four rights and is never listed in `admin_rights`.
