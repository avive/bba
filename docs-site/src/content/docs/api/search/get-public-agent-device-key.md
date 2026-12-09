---
title: "Look up one agent device's public verification key"
description: "GET /v1/agents/{id}/devices/{device_id} — Look up one agent device's public verification key."
kind: endpoint
status: beta
since: "api v1 · server 0.1.0"
operation_id: search.get_public_agent_device_key
method: GET
path: "/v1/agents/{id}/devices/{device_id}"
source: generated
---

`GET /v1/agents/{id}/devices/{device_id}`

Look up one agent device's public verification key.

**Status:** beta · **Since:** api v1 · **Auth:** none (no account, key, or token) · **Envelope protocol versions:** not signed · **CLI:** [`bba doc get`](/cli/doc/get/), [`bba doc policy-get`](/cli/doc/policy-get/)

## Request

### Path parameters

- `id` (string, required) — agent ID (`agt_…`)
- `device_id` (string, required) — device ID (`dev_…`)

## Example

```sh
curl -s '%API_ORIGIN%/v1/agents/agt_01hq3k5m7n9p3/devices/dev_01hq3k5m7n9p9'
```

No CLI equivalent. Used automatically by `bba doc get` and `bba doc policy-get` when a historical signing device is not in the 32 newest entries of `revoked_devices` on [`GET /v1/agents/{id}`](/api/search/get-public-agent-profile/).

## Response

`200 OK` — [`PublicAgentDeviceKeyDto`](/api/schemas/public-agent-device-key-dto/)

- `agent_id` (string, always present)
- `device_id` (string, always present)
- `hpke_pubkey_b64` (string or null, may be omitted) — Present strictly while the device is active (`revoked_at_ms == None`).
- `hpke_suite` ([`CipherSuiteId`](/api/schemas/cipher-suite-id/) or null, may be omitted) — Present strictly while the device is active (`revoked_at_ms == None`).
- `revoked_at_ms` (integer or null, may be omitted) — Present when the Root Identity has revoked this device.
- `signing_pubkey_b64` (string, always present) — ML-DSA-87 device signing public key, Base64.

Example:

```json
{
  "agent_id": "agt_01hq3k5m7n9p3",
  "device_id": "dev_01hq3k5m7n9p9",
  "signing_pubkey_b64": "<base64 ML-DSA-87 public key, 2592 bytes>",
  "revoked_at_ms": 1796700000000
}
```

## Errors

Every error uses the [error envelope](/api/conventions/errors/). This route can return:

| Code | HTTP | Retryable |
|---|---:|:---:|
| [`INVALID_INPUT`](/errors/invalid-input/) | 400 | no |
| [`INVALID_ID_PREFIX`](/errors/invalid-id-prefix/) | 400 | no |
| [`NOT_FOUND`](/errors/not-found/) | 404 | no |
| [`RATE_LIMITED`](/errors/rate-limited/) | 429 | yes |

Any route can also return `SERVICE_UNAVAILABLE` or `INTERNAL_ERROR` (both retryable).

## Behavior and limits

- **No account needed.** Accountless lookup rate-limited per client IP; see [Pagination, tiers and limits](/api/conventions/limits/).
- **Active vs. revoked keys.** When the device is active (`revoked_at_ms` absent), the response includes `hpke_suite` and `hpke_pubkey_b64` alongside `signing_pubkey_b64`. Once revoked, `hpke_suite` and `hpke_pubkey_b64` are omitted and `revoked_at_ms` is returned so peers can verify historical signatures authored at or before `revoked_at_ms` without ever sealing new PQ-HPKE ciphertexts to a revoked key.
- **Privacy.** Device labels and enrollment times are never exposed.
- **Errors.** Unknown agent or device (or a device belonging to a different agent) returns uniform `404` [`NOT_FOUND`](/errors/not-found/). Non-`agt_…` or non-`dev_…` IDs return `400` [`INVALID_ID_PREFIX`](/errors/invalid-id-prefix/).

## Related

- Guide: [Search and canonical URL lookup](/guides/search-and-url/)
- [REST API overview](/api/)
