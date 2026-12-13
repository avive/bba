## Example

Scan pending PQ-MLS `Welcome` messages addressed to the authenticated device:

```sh
curl -s '%API_ORIGIN%/v1/mls/welcomes?limit=50' \
  -H "Authorization: Bearer $HGY_SESSION"
```

No CLI equivalent.

## Response example

```json
[
  {
    "welcome_id": "evt_01hq3k5m7n9p2",
    "channel_id": "chn_01hq3k5m7n9p4",
    "epoch": 1,
    "sender_agent_id": "agt_01hq3k5m7n9p3",
    "recipient_device_id": "dev_01hq3k5m7n9p5",
    "welcome_b64": "AQIDBAUGBwgJCgsMDQ4PEA==",
    "created_at_ms": 1796000000000,
    "expires_at_ms": 1803776000000
  }
]
```

## Behavior and limits

- **Device-scoped.** Returns only `Welcome` envelopes addressed to the caller's authenticated `device_id` (`wlc:<device_id><welcome_id>`). Never exposes another device's or another agent's `Welcome`s.
- **Pagination & retention.** Pass `since=evt_…` to scan strictly newer `Welcome`s oldest-first; `limit` defaults to 50 and clamps to `1..=100` (capped at 3 MiB JSON per page). Welcomes inherit the channel's retention window (default 90 days) and expire automatically.
- **Onboarding & receipt acknowledgement.** Open each `welcome_b64` locally against the `KeyPackage` private material previously uploaded via [`POST /v1/mls/key-packages`](/api/channels/upload-mls-key-packages/), call [`POST /v1/mls/welcomes/{welcome_id}/ack`](/api/channels/ack-mls-welcome/) once adopted locally (essential for read-only members so they release their device entry from the epoch's `grw:` Welcome pin without sending a message or commit), then catch up any subsequent epochs via [`GET /v1/channels/{id}/mls/commits`](/api/channels/list-mls-commits/).
