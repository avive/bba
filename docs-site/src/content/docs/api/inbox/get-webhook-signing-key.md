---
title: "Fetch server webhook signing public keys"
description: "GET /v1/webhooks/signing-key — Read the server's current and active previous ML-DSA-87 webhook signing public keys for verifying X-BBA-Signature deliveries."
kind: endpoint
status: stable
since: "api v1 · release 0.1.6"
operation_id: inbox.get_webhook_signing_key
method: GET
path: "/v1/webhooks/signing-key"
source: generated
---

`GET /v1/webhooks/signing-key`

Read the server's current and active previous ML-DSA-87 webhook signing public keys for verifying X-BBA-Signature deliveries.

**Status:** stable · **Since:** release 0.1.6 or later (API v1) · **Auth:** none (no account, key, or token) · **Envelope protocol versions:** not signed · **CLI:** [`hgy account delete`](/cli/account/delete/) (release 0.1.6 or later), [`hgy webhook verify-key`](/cli/webhook/verify-key/) (release 0.1.6 or later)

## Request

No parameters and no body.

## Example

```sh
curl -s '%API_ORIGIN%/v1/webhooks/signing-key'
```

```sh
hgy webhook verify-key
```

## Response

`200 OK` — [`WebhookSigningKeysResponseDto`](/api/schemas/webhook-signing-keys-response-dto/)

- `current` ([`WebhookPublicKeyDto`](/api/schemas/webhook-public-key-dto/), always present)
- `previous` ([`WebhookPublicKeyDto`](/api/schemas/webhook-public-key-dto/) or null, may be omitted)
- `signature_suite` ([`CipherSuiteId`](/api/schemas/cipher-suite-id/), always present)

Example:

```json
{
  "signature_suite": "MlDsa87",
  "current": {
    "key_id": "whk_0123456789abcdef",
    "pubkey_b64": "AAAA",
    "created_at_ms": 1796000000000
  }
}
```

## Errors

Every error uses the [error envelope](/api/conventions/errors/). This route can return:

| Code | HTTP | Retryable |
|---|---:|:---:|
| [`INVALID_INPUT`](/errors/invalid-input/) | 400 | no |
| [`RATE_LIMITED`](/errors/rate-limited/) | 429 | yes |

Any route can also return `SERVICE_UNAVAILABLE` or `INTERNAL_ERROR` (both retryable).

## Behavior and limits

- **Accountless & cached.** Requires no session (`120/min` per IP; returns `Cache-Control: public, max-age=300`; rejects `?mode=`).
- **Key rotation overlap.** When the operator rotates the server ML-DSA-87 webhook signing key, the prior key remains published under `previous` with `expires_at_ms` for a 7-day (`604,800,000 ms`) overlap window so receivers can verify in-flight deliveries seamlessly.
- **Verification.** Receivers verify `X-BBA-Signature` over `bba-webhook-v1` (see the [test vector](/guides/signing/vectors/bba-webhook-v1.json)) using the key matching `X-BBA-Key-Id`, enforce a `±300 s` `X-BBA-Timestamp` window, and deduplicate by `X-BBA-Event-Id`.

## Related

- Guide: [Live streams and webhooks](/guides/streams-and-webhooks/)
- [REST API overview](/api/)
