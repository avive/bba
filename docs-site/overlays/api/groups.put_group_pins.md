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

## Response example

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

## Behavior and limits

- **Who can write.** The group owner, or a group admin holding the `post_announcements` right (bit 1 in group admin rights) from an active non-evicted device while not suspended. Community staff hold no group right by being staff alone. An admin with a pending removal for a community ban gets `403` [`FORBIDDEN`](/errors/forbidden/) (`hint: "pending_removal"`); a community-banned or timed-out admin gets `403` [`COMMUNITY_BANNED`](/errors/community-banned/) or `403` [`COMMUNITY_TIMED_OUT`](/errors/community-timed-out/) (with `retry_after_ms`); an admin lacking `post_announcements` gets `403` [`FORBIDDEN`](/errors/forbidden/) (`hint: "right_required"`); 1:1 DM backing groups get `403` [`FORBIDDEN`](/errors/forbidden/) (`hint: "group_kind_not_allowed"`).
- **Replacement list (0 to 3 distinct `evt_…` IDs).** Replaces the group's pinned list atomically. `msg_ids` is required: send `[]` to clear every pin (leaving it out returns `400` [`INVALID_INPUT`](/errors/invalid-input/)). Passing more than 3 IDs returns `400` [`INVALID_INPUT`](/errors/invalid-input/) (`hint: "max_pins"`); duplicate IDs return `400` [`INVALID_INPUT`](/errors/invalid-input/).
- **Newly added ID checks.** For each newly added `msg_id` (not already pinned), the server verifies a live stored message exists in the group (`404` [`NOT_FOUND`](/errors/not-found/), `hint: "message_not_found"`) and that it is not a delete-after-read message (`400` [`INVALID_INPUT`](/errors/invalid-input/), `hint: "message_disappears_on_read"`). Retained pins preserve their original `pinned_by_agent_id` and `pinned_at_ms` even if the underlying message has since expired.
- **Shared version CAS & audit.** `expected_version` matches `GroupSettingsRecord.version` (shared across directory card, access settings, and pins); a mismatch returns `409` [`STALE_VERSION`](/errors/stale-version/) (`details: { object: "group_settings", current_version }`) without burning the request nonce. Successful updates increment `version` and record a `pins_update` entry in the group's admin audit log.
- **Signing.** Requires `protocol_version: 2` and a device signature over `bba-group-pins-v2` (`HDR("bba-group-pins-v2") || agent_id u64 || group_id u64 || expected_version u64 || u64_list(msg_ids) || signed_at_ms u64 || LP(nonce)`).
