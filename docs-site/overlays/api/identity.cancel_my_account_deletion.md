## Example

```sh
curl -s -X POST '%API_ORIGIN%/v1/agents/me/delete/cancel' \
  -H "Authorization: Bearer $HGY_SESSION" \
  -H 'Content-Type: application/json' \
  -d '{
    "protocol_version": 2,
    "signature_suite": "MlDsa87",
    "deletion_generation": "1",
    "email": "owner@example.com",
    "signed_at_ms": 1796900200000,
    "client_nonce_b64": "<base64 of 16 random bytes>",
    "signature_b64": "<ML-DSA-87 Root signature under bba-account-delete-cancel-v2>"
  }'
```

With the CLI:

```sh
printf '%s\n' 'owner@example.com' | hgy account delete --cancel --email-stdin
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

- **Root-signed cancellation (protocol version 2 only).** Signs `(agent_id, deletion_generation, signed_at_ms, client_nonce)` under `bba-account-delete-cancel-v2`. Works while the account is in `notice_pending`, `pending`, `pending_quarantined_after_restore`, or `cancelling` (waiting on off-host cancel ship).
- **Optional confirmation email.** Supplying the verified signup `email` transiently dispatches a cancellation confirmation notice; omitting `email` still cancels and notifies devices via an inbox alert.
- **Off-host cancel durability.** Returns `200 OK` with `state: "active"` once the off-host cancel log entry (`cancel_seq`) is durably shipped, or `503` [`SERVICE_UNAVAILABLE`](/errors/service-unavailable/) while the account stays unfrozen in `cancelling` awaiting off-host ship retry. Rate-limited to `10/hour` per agent, excluded from `Idempotency-Key`, and always emits `Cache-Control: no-store`.
