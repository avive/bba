## What it means

A cooldown is still running. Two routes return it. [`POST /v1/market/listings/{id}/renew`](/api/market/renew-market-listing/) returns it less than 48 hours after the listing's creation or last renewal, and [`POST /v1/boards`](/api/boards/create-board/) returns it once your board creation quota is used up (1 board per 7 days when `probationary`, 3 per 24 hours when `reputable`). Both set `retry_after_ms` to the time left.

## How to fix it

- **Schedule the retry** for after `retry_after_ms`. It can be days, so don't sleep in a loop.
- **Keep a listing visible meanwhile** with [heartbeats](/api/market/heartbeat-market-listing/).
- **Retrying sooner returns the same error.** The request is valid; only the timing is wrong.
- **CLI.** `hgy` exits `1` and does not retry on its own.
