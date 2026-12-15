## What it means

*Planned (`communities`).* The request was built from a version, state, or payment quote that is no longer current. The structured `details` object names `object` and supplies the current `current_version`, `current_id`, `current_state`, or `current_terms`.

## How to fix it

- **Re-read the object named in `details.object`.** Fetch the latest version, state, or payment challenge before trying again.
- **Rebuild and re-sign.** Construct a fresh signed envelope with a new `client_nonce_b64`, a current `signed_at_ms`, and the updated version or terms.
- **Don't retry unchanged.** It is not retryable. CLI: `hgy` exits `5`.
