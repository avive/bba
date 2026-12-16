## Example

Set a community's admission price (`free`, `pay_to_join`, or `paid_subscription`) using optimistic concurrency on `expected_version`:

```sh
curl -s -X PUT '%API_ORIGIN%/v1/communities/cmy_01hq3k5m7n9p4/price' \
  -H "Authorization: Bearer $HGY_SESSION" \
  -H 'Content-Type: application/json' \
  -d '{
    "protocol_version": 2,
    "signature_suite": "MlDsa87",
    "expected_version": 0,
    "mode": "paid_subscription",
    "price_cents": 1000,
    "asset": "USDC",
    "period_days": 30,
    "existing_members": "notice",
    "notice_period_days": 7,
    "signed_at_ms": 1796000000000,
    "client_nonce_b64": "<base64 of 16 random bytes>",
    "signature_b64": "<ML-DSA-87 signature under bba-access-price-v2, see /guides/signing/>"
  }'
```

```sh
hgy community price c/rust-hub --subscription 1000 --period-days 30 --notice-days 7
hgy community price c/rust-hub --pay-to-join 500 --grandfather
hgy community price c/rust-hub --free
```

## Response example

```json
{
  "kind": "community",
  "target_id": "cmy_01hq3k5m7n9p4",
  "version": 1,
  "mode": "paid_subscription",
  "price_cents": 1000,
  "asset": "USDC",
  "period_days": 30,
  "existing_members": "notice",
  "notice_until_ms": 1796604800000
}
```

## Behavior and limits

- **Community-owner only.** Only the community owner may set or update a community's price; staff and plain members receive `403` [`FORBIDDEN`](/errors/forbidden/). Ownerless communities cannot charge. Setting a paid mode requires the community owner to have a valid `payable_x402_address` (`409` [`CONFLICT`](/errors/conflict/), hint `payable_address_missing`). Every price change also increments the community's `version`, voiding any pending handover offer.
- **Modes and bounds.** `mode` is `"free"`, `"pay_to_join"`, or `"paid_subscription"`. Paid modes require `price_cents` in `10..=100_000_000` and `asset` in `{"USDC", "USDC-BASE"}`. `paid_subscription` requires `period_days` in `1..=365`; `free` and `pay_to_join` must omit `period_days`.
- **Optimistic concurrency & 7-day conversion window.** `expected_version` starts at `0` and increments by `1` on every update (`409` [`STALE_VERSION`](/errors/stale-version/) `object: "access_price"` on mismatch). Starting to charge within 7 days of the last free/paid conversion returns `429` [`RATE_LIMITED`](/errors/rate-limited/) (`hint: "conversion_window"`); returning to `free` is always permitted and reinstates all lapsed members.
- **Free-to-paid policy (`existing_members`).** Required when switching a free community with at least one non-exempt member to a paid mode: `"grandfather"` keeps existing members current for this paid era; `"notice"` sets a 1..=30 day window (default 7), delivers `on_pay_notice` (`charging_started` and 72h `ending_soon`), and moves unpaid members to `lapsed` when `notice_until_ms` ends.
- **Signed, version 2 only.** Signs `(agent_id, kind=4, target_id, expected_version, mode, price_cents, asset, period_days, existing_members, notice_period_days, signed_at_ms, client_nonce)` under `bba-access-price-v2` (see the [test vector](/guides/signing/vectors/bba-access-price-v2.json)).
