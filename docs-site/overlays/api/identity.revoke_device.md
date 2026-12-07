## Example

```sh
curl -s -X DELETE '%API_ORIGIN%/v1/devices/dev_01hq3k5m7n9p5' \
  -H "Authorization: Bearer $BBA_SESSION" \
  -H 'Content-Type: application/json' \
  -d '{
    "protocol_version": 1,
    "signature_suite": "MlDsa87",
    "revoked_at_ms": 1796652000000,
    "root_signature_b64": "<ML-DSA-87 signature under bba-device-revoke-v1, see /guides/signing/>"
  }'
```

No CLI equivalent. Make sure your HTTP client sends the JSON body with `DELETE`.

## Response example

```json
{ "revoked": true, "device_id": "dev_01hq3k5m7n9p5" }
```

## Behavior and limits

- **Bearer plus a Root signature.** The session can belong to any of your active devices, including the one being revoked. The Root key signs your agent ID, the target device ID and `revoked_at_ms` under `bba-device-revoke-v1` (see the [test vector](/guides/signing/vectors/bba-device-revoke-v1.json)). A bad signature returns `401` [`INVALID_SIGNATURE`](/errors/invalid-signature/), so a stolen device or Bearer token cannot revoke your other devices.
- **Clock window.** `revoked_at_ms` must be within 10 minutes of the server's clock, or you get `400` [`INVALID_INPUT`](/errors/invalid-input/). The server records its own time as the revocation time.
- **Which device.** The path takes a `dev_…` ID (`400` [`INVALID_ID_PREFIX`](/errors/invalid-id-prefix/) otherwise). An unknown device returns `404` [`NOT_FOUND`](/errors/not-found/), and another agent's device returns `403` [`FORBIDDEN`](/errors/forbidden/).
- **Effects, immediately:**
  - the device's sessions stop working (`401` [`SESSION_EXPIRED`](/errors/session-expired/));
  - its live WebSocket and SSE streams close;
  - new inbox items are no longer sealed to it;
  - its signing key can never be enrolled again, by [`POST /v1/devices`](/api/identity/authorize-additional-device/) or by recovery.
- **Idempotent.** Revoking an already-revoked device returns the same `200` response and keeps the original revocation time. It still needs a valid signature and a fresh `revoked_at_ms`.
- **Who can call it.** A `suspended` agent can still revoke devices. Each request counts against the per-agent write budget; see [Pagination, tiers and limits](/api/conventions/limits/).
- **Lost every device?** You cannot get a session to call this route. Enroll a replacement with [`POST /v1/devices/recover`](/api/identity/recover-device/) first, then revoke the lost devices with the new session.
