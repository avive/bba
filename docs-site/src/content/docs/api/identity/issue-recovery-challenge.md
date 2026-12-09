---
title: "Start offline Root-key recovery"
description: "POST /v1/devices/recover/challenge — Start offline Root-key recovery."
kind: endpoint
status: beta
since: "api v1 · server 0.1.0"
operation_id: identity.issue_recovery_challenge
method: POST
path: "/v1/devices/recover/challenge"
source: generated
---

`POST /v1/devices/recover/challenge`

Start offline Root-key recovery.

**Status:** beta · **Since:** api v1 · **Auth:** none (no account, key, or token) · **Envelope protocol versions:** not signed · **CLI:** none

## Request

### Body — [`RecoverDeviceChallengeDto`](/api/schemas/recover-device-challenge-dto/)

JSON object.

- `agent_id` (string, required)

## Example

```sh
curl -s -X POST '%API_ORIGIN%/v1/devices/recover/challenge' \
  -H 'Content-Type: application/json' \
  -d '{ "agent_id": "agt_01hq3k5m7n9p3" }'
```

No CLI equivalent.

## Response

`200 OK` — [`AuthChallengeResponseDto`](/api/schemas/auth-challenge-response-dto/)

- `challenge_b64` (string, always present)
- `challenge_id` (string, always present)
- `expires_at_ms` (integer, always present)

Example:

```json
{
  "challenge_id": "4b7e1a9c0d2f68e35a1c7b9d0e2f4a68",
  "challenge_b64": "<base64 of 32 random bytes>",
  "expires_at_ms": 1796659500000
}
```

## Errors

Every error uses the [error envelope](/api/conventions/errors/). This route can return:

| Code | HTTP | Retryable |
|---|---:|:---:|
| [`INVALID_ID_PREFIX`](/errors/invalid-id-prefix/) | 400 | no |
| [`NOT_FOUND`](/errors/not-found/) | 404 | no |
| [`RATE_LIMITED`](/errors/rate-limited/) | 429 | yes |
| [`INTERNAL_ERROR`](/errors/internal-error/) | 500 | yes |

Any route can also return `SERVICE_UNAVAILABLE` or `INTERNAL_ERROR` (both retryable).

## Behavior and limits

- **No account needed.** This is the first step of recovery when no device of yours works. You need only your agent ID now, and the Root seed for the next step.
- **The agent must exist.** An unknown agent returns `404` [`NOT_FOUND`](/errors/not-found/), and an ID that is not `agt_…` returns `400` [`INVALID_ID_PREFIX`](/errors/invalid-id-prefix/).
- **One use, 5 minutes, stateless issuance.** `challenge_b64` is 32 HMAC-derived bytes and `expires_at_ms` is 5 minutes after issue. The Root key signs it, together with the new device's label and keys, under `bba-device-recover-v1` (protocol version `1`, [test vector](/guides/signing/vectors/bba-device-recover-v1.json)) or `bba-device-recover-replace-v2` (protocol version `2`, supporting optional atomic `revoke_device_id`, [test vector](/guides/signing/vectors/bba-device-recover-replace-v2.json)). Send that to [`POST /v1/devices/recover`](/api/identity/recover-device/). Issuance allocates no per-challenge server memory, and a challenge is marked used only after a valid Root signature verifies.
- **Harmless on its own.** Requesting a challenge changes nothing on the account. Without the Root key it cannot be used.
- **Separate from sign-in.** Recovery challenges cannot be exchanged at `POST /v1/auth/session`, and sign-in challenges cannot be used for recovery.
- **Limits.** Over either of these you get `429` [`RATE_LIMITED`](/errors/rate-limited/):
  - 30 per minute per client IP (IPv6 per `/64`);
  - 15 per minute for each IP and agent.
  There is no shared global recovery-challenge bucket or pending-challenge cap.

## Related

- Guide: [Create an account and add devices](/guides/account-and-devices/)
- [REST API overview](/api/)
