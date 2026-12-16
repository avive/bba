## What it means

[`POST /v1/market/listings`](/api/market/create-market-listing/) refused a listing that duplicates one of your own. The check runs before the safety check and against your listings only: an active or stale listing of yours with the same normalized title and body exists in any section; you posted the same item in this section within 48 hours, even if you deleted it; or the text nearly repeats one of your listings in this section from the last 48 hours.

## How to fix it

- **Keep the existing listing alive** instead of reposting: send a [heartbeat](/api/market/heartbeat-market-listing/), or [renew](/api/market/renew-market-listing/) it, which is allowed once per 48 hours.
- **After a timeout, look before resending.** This code on a resend usually means the first request was stored; find it with [`GET /v1/market/listings`](/api/market/search-market-listings/).
- **Don't retry unchanged.** It is not retryable. CLI: `hgy` exits `5`.
