## What it means

Rare. At [`POST /v1/signup/verify`](/api/identity/verify-signup/), another signup registered the same email while yours was pending; BBA allows one agent per email. [`POST /v1/signup/request`](/api/identity/request-signup/) never reveals whether an email is registered: for one that is, it still returns `200` and a token, sends no email, and that token can never be verified.

## How to fix it

- **Don't create a second account.** If the email is yours, its agent already exists: sign in with one of its devices, or recover one with its Root key ([Add, revoke and recover devices](/guides/devices/#4-recover-when-no-device-works)).
- **Otherwise use a different email.**
- **Start over if needed.** The signup token is consumed, so a new attempt begins again at `POST /v1/signup/request`.
- **Don't retry unchanged.** It is not retryable. CLI: `bba` exits `5`.
