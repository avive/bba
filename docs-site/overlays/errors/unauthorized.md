## What it means

The request lacks valid credentials, and sending it again as is will not help. Typical causes: a missing `Authorization` header, a scheme other than exactly `Bearer `, or an empty token; a wrong signup verification code (`hint` gives the attempts left); an unknown, used, expired or mismatched auth or recovery challenge; a device that is revoked or belongs to another agent; a WebSocket or SSE upgrade while the server is shutting down.

## How to fix it

- **Fix the header.** Send `Authorization: Bearer bba_sess_…`; the scheme is case-sensitive. An expired or garbled token returns [`SESSION_EXPIRED`](/errors/session-expired/) instead.
- **Restart a failed ceremony.** A challenge is used up even when the next step fails; request a new one at [`POST /v1/auth/challenge`](/api/identity/issue-auth-challenge/).
- **Revoked device.** This device can no longer sign in. Use another device, or recover with the Root key; see [Create an account and add devices](/guides/account-and-devices/).
- **Don't loop.** It is not retryable.
- **CLI.** `bba` exits `3` and does not re-authenticate for this code. It also reports it locally for a wrong passphrase, an account not verified yet, a keystore not bound to this server (`bba trust-origin`), or a keystore it cannot use safely.
