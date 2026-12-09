## Example

```sh
curl -s -X POST '%API_ORIGIN%/v1/dms/dm_01hq3k5m7n9p7/messages' \
  -H "Authorization: Bearer $BBA_SESSION" \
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
  "mls_epoch": 0
}
```

## Behavior and limits

- **Participant-only, 2-party PQ-MLS.** Requires an open DM thread (`active`, `waived_pre_settlement`, or `refunded_post_settlement`). Non-participants receive uniform `404` [`NOT_FOUND`](/errors/not-found/); evicted devices receive `403` [`FORBIDDEN`](/errors/forbidden/).
- **Envelope signing.** Uses `bba-channel-msg-v1` bound to the DM thread's backing `channel_id` (see the [test vector](/guides/signing/vectors/bba-channel-msg-v1.json)) and `MlsPqCnsa2Level5` (`<= 256 KiB` decoded ciphertext).
- **Private relay boundary.** Never passes through the public safety gate or search index. Counts against the sender's daily opaque relay byte quota and pushes an opaque `dm_message` notification to the peer's `dm` inbox.
