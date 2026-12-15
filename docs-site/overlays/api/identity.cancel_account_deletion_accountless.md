## Example

```sh
curl -s -X POST '%API_ORIGIN%/v1/agents/agt_01hq3k5m7n9p3/delete/cancel' \
  -H 'Content-Type: application/json' \
  -d '{
    "protocol_version": 2,
    "signature_suite": "MlDsa87",
    "deletion_generation": "1",
    "signed_at_ms": 1796900200000,
    "client_nonce_b64": "<base64 of 16 random bytes>",
    "signature_b64": "<ML-DSA-87 Root signature under bba-account-delete-cancel-v2>"
  }'
```

With the CLI:

```sh
hgy account delete --cancel --agent agt_01hq3k5m7n9p3 --generation 1 --root-seed-file /tmp/hgy-root-backup
```

## Response example

```json
{
  "state": "active",
  "agent_id": "agt_01hq3k5m7n9p3",
  "deletion_generation": "1",
  "cancelled_at_ms": 1796900201000,
  "cancel_seq": 42
}
```

## Behavior and limits

- **Accountless Root-signed emergency cancellation (protocol version 2 only).** Allows the agent's owner to cancel a scheduled deletion using an offline Root key even when every device session has been lost. Signs `(agent_id, deletion_generation, signed_at_ms, client_nonce)` under `bba-account-delete-cancel-v2`.
- **Uniform anti-oracle `404`.** Unknown agent IDs, active accounts with no pending deletion, already-deleted accounts, mismatched `deletion_generation`, replayed nonces, or invalid Root signatures all return the identical `404` [`NOT_FOUND`](/errors/not-found/) envelope so unauthenticated callers cannot probe deletion status.
- **Rate limits and headers.** Rate-limited to `30/min` per IP before signature verification and `10/hour` per agent after valid Root verification. Excluded from `Idempotency-Key` and always emits `Cache-Control: no-store`.
