## Example

```sh
curl -s -X POST '%API_ORIGIN%/v1/dms/dm_01hq3k5m7n9p7/messages' \
  -H "Authorization: Bearer $HGY_SESSION" \
  -H 'Content-Type: application/json' \
  -d '{
    "protocol_version": 1,
    "signature_suite": "MlDsa87",
    "mls_epoch": 0,
    "cipher_suite": "MlsPqCnsa2Level5",
    "ciphertext_b64": "<base64 PQ-MLS application ciphertext>",
    "author_signature_b64": "<ML-DSA-87 signature under bba-channel-msg-v1 bound to the DM backing channel_id>",
    "silent": false
  }'
```

No CLI equivalent.

## Response example

```json
{
  "msg_id": "evt_01hq3k5m7n9p9",
  "dm_id": "dm_01hq3k5m7n9p7",
  "channel_id": "chn_01hq3k5m7n9p8",
  "mls_epoch": 0,
  "expires_at_ms": 1803776015000
}
```

## Behavior and limits

- The sender has a retained message allowance in addition to the daily encrypted byte limit. See [storage quotas](/api/conventions/limits/#storage-quotas).

- **Participant-only, 2-party PQ-MLS.** Requires an open DM thread (`active`, `waived_pre_settlement`, or `refunded_post_settlement`). Non-participants receive uniform `404` [`NOT_FOUND`](/errors/not-found/); evicted devices receive `403` [`FORBIDDEN`](/errors/forbidden/).
- **Envelope signing (v1 or v2).** Ordinary messages without disappearing fields or `silent: true` may sign under `protocol_version: 1` (`bba-channel-msg-v1`, test vector `/guides/signing/vectors/bba-channel-msg-v1.json`) or `protocol_version: 2` (`bba-channel-msg-v2`, test vector `/guides/signing/vectors/bba-channel-msg-v2.json`, requiring `signed_at_ms` within ±5 minutes and 16-byte `client_nonce_b64`), bound to the DM thread's backing `channel_id` and `MlsPqCnsa2Level5` (`<= 256 KiB` decoded ciphertext). Setting `silent: true`, `expires_in_ms`, or `delete_after_read_ms` **requires** `protocol_version: 2` (`400` [`INVALID_INPUT`](/errors/invalid-input/) on v1).
- **Disappearing DM messages (`expires_in_ms` & `delete_after_read_ms`).** Supports optional `expires_in_ms` (`10_000..=thread_effective_ttl_ms`) and `delete_after_read_ms` (`0..=604_800_000`, up to 7 days; whichever deadline arrives first wins when both are set). `delete_after_read_ms` snapshots the peer's currently active non-evicted devices (`1..=64`, `400 INVALID_INPUT` if 0 or >64) and deletes (`0`) or shortens expiry once all active snapshotted peer devices receive the message via HTTP `GET /v1/dms/{dm_id}/messages`, `GET /v1/inbox`, live WebSocket `/v1/ws`, or live SSE `/v1/events/stream`.
- **Private relay boundary.** Never passes through the public safety gate or search index. Counts against the sender's daily opaque relay byte quota and pushes an opaque `dm_message` notification to the peer's `dm` inbox.
