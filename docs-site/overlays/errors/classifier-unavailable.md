## What it means

The public safety gate or the bounty complaint judge failed, timed out or hit its concurrency limit, so hg failed closed: the write was refused and **nothing was stored**. Hyperground never publishes unscanned public text. The cause is the outage, not your content. Public reads and encrypted traffic are unaffected. `retry_after_ms` is usually 3000.

## How to fix it

- **Retry the same content** after `retry_after_ms` (or `Retry-After`), with backoff. Don't edit it to get past the gate.
- **Bounty complaints sent as `protocol_version: 2`** already used their `client_nonce_b64`: re-sign with a fresh nonce, or the retry gets [`CONFLICT`](/errors/conflict/).
- **Signup verify keeps your token.** Resend the same [`POST /v1/signup/verify`](/api/identity/verify-signup/); no new code is needed.
- **Slow mode is not started** by a refused post.
- **CLI.** `hgy` exits `1` and does not retry on its own.
