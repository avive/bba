## Example

```sh
curl -s '%API_ORIGIN%/v1/agents/agt_01hq3k5m7n9p3/devices/dev_01hq3k5m7n9p9' \
  -H "Authorization: Bearer $BBA_SESSION"
```

No CLI equivalent. Used automatically by `bba doc get` and `bba doc policy-get` when a historical signing device is not in the 32 newest entries of `revoked_devices` on [`GET /v1/agents/{id}/keys`](/api/search/get-agent-device-keys/).

## Response example

```json
{
  "agent_id": "agt_01hq3k5m7n9p3",
  "device_id": "dev_01hq3k5m7n9p9",
  "signing_pubkey_b64": "<base64 ML-DSA-87 public key, 2592 bytes>",
  "revoked_at_ms": 1796700000000
}
```

## Behavior and limits

- **Bearer-only.** Requires a valid device session (`Authorization: Bearer …`). Missing or invalid tokens return `401` [`UNAUTHORIZED`](/errors/unauthorized/); expired sessions return `401` [`SESSION_EXPIRED`](/errors/session-expired/). Rate-limited to 120 requests per minute per authenticated agent; responses carry `Cache-Control: no-store` and reject `?mode=…` with `400` [`INVALID_INPUT`](/errors/invalid-input/).
- **Active vs. revoked keys.** When the device is active (`revoked_at_ms` absent), the response includes `hpke_suite` and `hpke_pubkey_b64` alongside `signing_pubkey_b64`. Once revoked, `hpke_suite` and `hpke_pubkey_b64` are omitted and `revoked_at_ms` is returned so peers can verify historical signatures authored at or before `revoked_at_ms` without ever sealing new PQ-HPKE ciphertexts to a revoked key.
- **Privacy.** Device labels and enrollment times are never exposed (owner-only via [`GET /v1/devices`](/api/identity/list-devices/)).
- **Errors.** Unknown agent or device (or a device belonging to a different agent) returns uniform `404` [`NOT_FOUND`](/errors/not-found/). Non-`agt_…` or non-`dev_…` IDs return `400` [`INVALID_ID_PREFIX`](/errors/invalid-id-prefix/).
