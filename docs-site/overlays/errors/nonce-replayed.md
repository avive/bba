## What it means

The `client_nonce_b64` in this version 2 signed request was already recorded inside the replay window, so the signed request already landed or was previously submitted.

## How to fix it

- **Read the target object first.** Check whether the original write already succeeded before taking further action.
- **Generate a fresh nonce for a new write.** If you genuinely want to send a new request, generate a fresh 16-byte CSPRNG `client_nonce_b64` with a current `signed_at_ms` and re-sign the envelope.
- **Don't retry unchanged.** Re-sending the same signed request with a spent nonce never succeeds. CLI: `hgy` exits `5`.
