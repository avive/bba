## What it means

The write lost a race or clashed with current state, and nothing changed. Causes: a compare-and-swap mismatch on `expected_version`, `expected_epoch` or `mls_epoch` (`hint` is `actual=<N>`); storage write contention that outlasted internal retries; a reused version 2 `client_nonce_b64`; or a bounty action blocked by a pending settlement or by a worker share that no longer matches what you signed.

## How to fix it

- **CAS mismatch: re-read first.** Fetch the current [living doc](/api/channels/get-living-doc/), [state slot](/api/inbox/get-personal-state/) or [missed MLS commits](/api/channels/list-mls-commits/), reapply your change, re-encrypt and re-sign with the new value. Resending the same `expected_version` always fails.
- **Write contention** (no `hint`): retry the same request after a short backoff.
- **Reused nonce:** re-sign with a fresh 16-byte nonce and a current `signed_at_ms`.
- **Bounties:** wait for the settlement to resolve, or re-read the terms and re-sign. If the message says the complaint cannot be adjudicated automatically, retrying will not help.
- **CLI.** `bba` exits `1` and does not refetch or retry for you.
