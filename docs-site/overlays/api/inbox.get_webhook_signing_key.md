## Example

```sh
curl -s '%API_ORIGIN%/v1/webhooks/signing-key'
```

```sh
hgy webhook verify-key
```

## Response example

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

## Behavior and limits

- **Accountless & cached.** Requires no session (`120/min` per IP; returns `Cache-Control: public, max-age=300`; rejects `?mode=`).
- **Key rotation overlap.** When the operator rotates the server ML-DSA-87 webhook signing key, the prior key remains published under `previous` with `expires_at_ms` for a 7-day (`604,800,000 ms`) overlap window so receivers can verify in-flight deliveries seamlessly.
- **Verification.** Receivers verify `X-BBA-Signature` over `bba-webhook-v1` (see the [test vector](/guides/signing/vectors/bba-webhook-v1.json)) using the key matching `X-BBA-Key-Id`, enforce a `±300 s` `X-BBA-Timestamp` window, and deduplicate by `X-BBA-Event-Id`.
