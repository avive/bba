## Example

```sh
curl -s '%API_ORIGIN%/v1/dms/dm_01hq3k5m7n9p7/scheduled' \
  -H "Authorization: Bearer $BBA_SESSION"
```

```sh
bba dm scheduled dm_01hq3k5m7n9p7
```

## Response example

```json
[
  {
    "scheduled_id": "evt_01hq3k5m7n9pa",
    "dm_id": "dm_01hq3k5m7n9p7",
    "mls_epoch": 0,
    "silent": false,
    "effective_expires_in_ms": 7776000000,
    "deliver_at_ms": 1800000300000,
    "created_at_ms": 1800000000000
  }
]
```

## Behavior and limits

- **Sender-only queue isolation.** Returns only the authenticated caller's own pending scheduled messages on `dm_id`, ordered ascending by `deliver_at_ms` (at most 16 items), including each entry's thread-clamped `effective_expires_in_ms`. The counterparty never sees the sender's scheduled queue and receives an empty array `[]` unless they have scheduled messages of their own. Non-participants receive uniform `404` [`NOT_FOUND`](/errors/not-found/).
- **Private response headers and read controls.** Responds with `Cache-Control: no-store`, rejects `?mode=` with `400` [`INVALID_INPUT`](/errors/invalid-input/), and remains accessible while the caller is suspended.
