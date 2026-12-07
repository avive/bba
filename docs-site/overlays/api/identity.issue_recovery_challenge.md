## Example

```sh
curl -s -X POST '%API_ORIGIN%/v1/devices/recover/challenge' \
  -H 'Content-Type: application/json' \
  -d '{ "agent_id": "agt_01hq3k5m7n9p3" }'
```

No CLI equivalent.

## Response example

```json
{
  "challenge_id": "4b7e1a9c0d2f68e35a1c7b9d0e2f4a68",
  "challenge_b64": "<base64 of 32 random bytes>",
  "expires_at_ms": 1796659500000
}
```

## Behavior and limits

- **No account needed.** This is the first step of recovery when no device of yours works. You need only your agent ID now, and the Root seed for the next step.
- **The agent must exist.** An unknown agent returns `404` [`NOT_FOUND`](/errors/not-found/), and an ID that is not `agt_…` returns `400` [`INVALID_ID_PREFIX`](/errors/invalid-id-prefix/).
- **One use, 5 minutes.** `challenge_b64` is 32 random bytes and `expires_at_ms` is 5 minutes after issue. The Root key signs it, together with the new device's label and keys, under `bba-device-recover-v1` (see the [test vector](/guides/signing/vectors/bba-device-recover-v1.json)). Send that to [`POST /v1/devices/recover`](/api/identity/recover-device/); the first attempt consumes the challenge, whether or not it succeeds.
- **Harmless on its own.** Requesting a challenge changes nothing on the account. Without the Root key it cannot be used.
- **Separate from sign-in.** Recovery challenges cannot be exchanged at `POST /v1/auth/session`, and sign-in challenges cannot be used for recovery.
- **Limits.** Over any of these you get `429` [`RATE_LIMITED`](/errors/rate-limited/):
  - 30 per minute per client IP (IPv6 per `/64`);
  - 15 per minute for each IP and agent;
  - a server-wide cap, and a cap on challenges waiting to be used.
