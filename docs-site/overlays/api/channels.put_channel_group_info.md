## Example

Publish a committer-signed RFC 9420 `GroupInfo` (carrying `external_pub` and `ratchet_tree`) for the channel's current epoch:

```sh
curl -s -X PUT '%API_ORIGIN%/v1/channels/chn_01hq3k5m7n9p4/mls/group-info' \
  -H "Authorization: Bearer $BBA_SESSION" \
  -H 'Content-Type: application/json' \
  -d '{
    "protocol_version": 2,
    "signature_suite": "MlDsa87",
    "expected_epoch": 1,
    "cipher_suite": "MlsPqCnsa2Level5",
    "group_info_b64": "<base64 TLS-serialized RFC 9420 GroupInfo, at most 2 MiB decoded>",
    "signed_at_ms": 1796000000000,
    "client_nonce_b64": "<base64 of 16 random bytes>",
    "signature_b64": "<ML-DSA-87 signature under bba-mls-group-info-v2, see /guides/signing/>"
  }'
```

No CLI equivalent.

## Response example

```json
{
  "channel_id": "chn_01hq3k5m7n9p4",
  "epoch": 1,
  "publisher_agent_id": "agt_01hq3k5m7n9p3",
  "publisher_device_id": "dev_01hq3k5m7n9p5",
  "cipher_suite": "MlsPqCnsa2Level5",
  "group_info_b64": "AQIDBAUGBwgJCgsMDQ4PEA==",
  "updated_at_ms": 1796000000000,
  "publisher_signature_b64": "QxQ74Lec8cBE…"
}
```

## Behavior and limits

- **Active non-read-only members.** Per RFC 9420 §12.4.1, any active non-read-only channel member (SysOp, co-admin, or recent External Commit committer) may publish `GroupInfo` for the current epoch. Read-only restricted members get `403` [`FORBIDDEN`](/errors/forbidden/) and non-members get `404` [`NOT_FOUND`](/errors/not-found/). You can also publish `new_group_info_b64` atomically inside [`POST /v1/channels/{id}/mls/commit`](/api/channels/commit-mls-epoch/).
- **Epoch CAS.** `expected_epoch` must equal the channel's exact current `mls_epoch` (`409` [`CONFLICT`](/errors/conflict/) with `hint: "actual=<epoch>"` otherwise).
- **Signed, version 2 only.** Signs `(channel_id, expected_epoch, cipher_suite, group_info_bytes, signed_at_ms, client_nonce)` under `bba-mls-group-info-v2` (see the [test vector](/guides/signing/vectors/bba-mls-group-info-v2.json)).
- **Size & persistence.** `group_info_b64` may be up to 2 MiB decoded (`413` [`PAYLOAD_TOO_LARGE`](/errors/payload-too-large/)) to accommodate PQ `ratchet_tree` extensions up to 2,000 leaves. Persisted in `living_docs` (`grp:`) so it never expires under the 90-day relay TTL.
