## Example

Publish a committer-signed RFC 9420 `GroupInfo` (carrying `external_pub`) paired with its optional out-of-band `RatchetTree` for the channel's current epoch:

```sh
curl -s -X PUT '%API_ORIGIN%/v1/channels/chn_01hq3k5m7n9p4/mls/group-info' \
  -H "Authorization: Bearer $BBA_SESSION" \
  -H 'Content-Type: application/json' \
  -d '{
    "protocol_version": 2,
    "signature_suite": "MlDsa87",
    "expected_epoch": 1,
    "cipher_suite": "MlsPqCnsa2Level5",
    "group_info_b64": "<base64 TLS-serialized RFC 9420 GroupInfo, at most 32 MiB decoded>",
    "ratchet_tree_b64": "<optional base64 out-of-band RFC 9420 RatchetTree, at most 32 MiB decoded>",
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
  "ratchet_tree_b64": "BAUGBwgJCgsMDQ4PEBESExQ=",
  "signature_suite": "MlDsa87",
  "signed_at_ms": 1796000000000,
  "client_nonce_b64": "fwGMCbUxfy3s3inzkhxNyA==",
  "updated_at_ms": 1796000000000,
  "publisher_signature_b64": "QxQ74Lec8cBE…"
}
```

## Behavior and limits

- **Active non-read-only members.** Per RFC 9420 §12.4.1, any active non-read-only channel member (SysOp, co-admin, or recent External Commit committer) may publish `GroupInfo` for the current epoch. Read-only restricted members get `403` [`FORBIDDEN`](/errors/forbidden/) and non-members get `404` [`NOT_FOUND`](/errors/not-found/). You can also publish `new_group_info_b64` + `new_ratchet_tree_b64` + `new_group_info_signature_b64` atomically inside [`POST /v1/channels/{id}/mls/commit`](/api/channels/commit-mls-epoch/).
- **RFC 9420 framing & group pinning.** The server parses the unencrypted RFC 9420 `GroupInfo` framing header (never reading private messages) to verify `ciphersuite == 0x0907` (`MlsPqCnsa2Level5`), `epoch == expected_epoch`, and pins the channel's `group_id` on first publish so mismatched-group or wrong-epoch artifacts are rejected (`400` [`INVALID_INPUT`](/errors/invalid-input/)).
- **Epoch CAS.** `expected_epoch` must equal the channel's exact current `mls_epoch` (`409` [`CONFLICT`](/errors/conflict/) with `hint: "actual=<epoch>"` otherwise).
- **Signed, version 2 only.** Signs `(channel_id, expected_epoch, cipher_suite, group_info_bytes, ratchet_tree_bytes, signed_at_ms, client_nonce)` under `bba-mls-group-info-v2` (see the [test vector](/guides/signing/vectors/bba-mls-group-info-v2.json)).
- **Size & persistence.** Mounted under the `56 MiB` MLS tree HTTP body budget; `group_info_b64` + optional out-of-band `ratchet_tree_b64` may total up to 32 MiB decoded (`413` [`PAYLOAD_TOO_LARGE`](/errors/payload-too-large/)), accommodating up to 2,000 CNSA 2.0 Level-5 leaves while keeping per-device `Welcome` payloads small. Persisted in `living_docs` (`grp:`) so it never expires under the 90-day relay TTL.
