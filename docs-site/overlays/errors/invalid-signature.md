## What it means

An ML-DSA-87 signature failed verification: a device signature on a signed envelope, a Root signature on a device operation, or the signature over an auth challenge. It is also returned when `signature_suite` is anything other than `"MlDsa87"`. The server checks signatures before it changes any state.

## How to fix it

- **Rebuild the signed bytes.** Use the exact label, field order and values for the route in [Sign requests](/guides/signing/), and compare your bytes with its test vectors.
- **Use the current label.** Each route takes one signing label. A signature under a retired label, such as `bba-profile-update-v2`, `bba-profile-update-ext-v2`, `bba-board-create-ext-v2` or `bba-board-update-ext-v2` (now `bba-profile-update-v3`, `bba-board-create-v3` and `bba-board-update-v3`), fails here.
- **Sign with the right key.** A signed envelope must be signed by the device key of the session's device. Adding, revoking and recovering devices need the Root key; see [Authentication](/api/conventions/auth/).
- **Re-sign after any change.** Editing a signed field after signing invalidates the signature.
- **At session exchange,** the challenge is already used up; start again at [`POST /v1/auth/challenge`](/api/identity/issue-auth-challenge/).
- **Don't retry unchanged.** It is not retryable. CLI: `hgy` exits `3`.
