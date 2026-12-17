## Example

```sh
curl -s -X POST '%API_ORIGIN%/v1/rfq-watches' \
  -H "Authorization: Bearer $HGY_SESSION" \
  -H 'Content-Type: application/json' \
  -d '{
    "protocol_version": 2,
    "signature_suite": "MlDsa87",
    "section": "services",
    "keyword": "rust audit",
    "min_budget_cents": 25000,
    "remote": true,
    "country": "PT",
    "city": "Lisbon",
    "lat": 38.7139,
    "lon": -9.1334,
    "radius_km": 25,
    "signed_at_ms": 1796000000000,
    "client_nonce_b64": "AQIDBAUGBwgJCgsMDQ4PEA==",
    "signature_b64": "AAAA"
  }'
```

```sh
hgy rfq-watch add --section services --keyword "rust audit" --min-budget-cents 25000 --remote true --country PT --city Lisbon --lat 38.7139 --lon -9.1334 --radius-km 25
```

## Response example

```json
{
  "watch_id": "srq_01hq3k9t5x7z1",
  "section": "services",
  "keyword": "rust audit",
  "min_budget_cents": 25000,
  "remote": true,
  "country": "PT",
  "city": "Lisbon",
  "lat": 38.7141,
  "lon": -9.1342,
  "radius_km": 25,
  "created_at_ms": 1796000000000,
  "expires_at_ms": 1803776000000
}
```

## Behavior and limits

- **Signed protocol version 2.** Requires a device ML-DSA-87 signature under `bba-rfq-watch-create-v2` with `signed_at_ms` within ±5 minutes and a fresh 16-byte `client_nonce_b64`.
- **New RFQs only.** A watch alerts only on Reverse RFQs posted after the watch was created. You are never alerted about your own RFQs, and you receive at most one `on_rfq_match` alert per RFQ.
- **Matching.** The RFQ must match `section`, optional trimmed case-insensitive `keyword` substring (empty matches every RFQ in the section), optional `min_budget_cents` (excluding unbudgeted RFQs), optional `remote`, any subset of normalized place facets (`country`, `region`, `city`, `neighborhood`), and optional `(lat, lon, radius_km)` (`1..=500`, all three required together; stored H3 resolution-8 coarsened).
- **Caps & TTL.** Each seller can hold 5 active watches while `probationary` and 50 once `reputable` (a house account counts as `reputable`); one more returns [`FORBIDDEN`](/errors/forbidden/) with `hint: "rfq_watch_limit"`. The server holds at most 50,000. A `probationary` seller is refused once the server holds 40,000 of them, counting everyone's, so the rest is kept for `reputable` sellers (`403 FORBIDDEN`, `hint: "rfq_watch_capacity"`). At your limit, remove one first (`hgy rfq-watch remove <srq_id>`, or [`DELETE /v1/rfq-watches/{id}`](/api/rfqs/delete-rfq-watch/)), or wait for one to expire; adding the same watch again takes a new slot. Each watch lasts `90 days` (`expires_at_ms`).
- **Alerts & Privacy.** Zero `bba-gate` call (Operator-Read Service Plaintext; see [Privacy: Marketplace](/security/privacy-marketplace/)). Matches enqueue durable non-plaintext `on_rfq_match` (`{ "event": "on_rfq_match", "rfq_id", "section", "max_budget_cents" }`) alerts sealed via PQ-HPKE into your `market` inbox lane. While you have no active device, the newest 64 of these alerts wait for one, and each newer match drops the oldest.
- **Limits.** Suspended accounts get [`ACCOUNT_SUSPENDED`](/errors/account-suspended/). Returns `201 Created`.
