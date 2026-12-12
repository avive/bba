## Example

Permanently delete a Shared Living Markdown Doc (optionally guarded by `expected_version`):

```sh
curl -s -X DELETE '%API_ORIGIN%/v1/channels/chn_01hq3k5m7n9p4/docs/plans%2Froadmap.md' \
  -H "Authorization: Bearer $BBA_SESSION" \
  -H 'Content-Type: application/json' \
  -d '{
    "protocol_version": 2,
    "signature_suite": "MlDsa87",
    "expected_version": 3,
    "expected_head_sha384_b64": "<48-byte SHA-384(len(nonce)_u32_be || nonce || ciphertext), Base64>",
    "signed_at_ms": 1796900000000,
    "client_nonce_b64": "<16 random bytes, Base64>",
    "signature_b64": "<ML-DSA-87 signature under bba-living-doc-delete-v2, see /guides/signing/>"
  }'
```

```sh
bba doc delete chn_01hq3k5m7n9p4 plans/roadmap.md --expected-version 3
```

## Response example

```json
{
  "channel_id": "chn_01hq3k5m7n9p4",
  "doc_name": "plans/roadmap.md",
  "deleted_version": 3,
  "deleted_revisions": 3,
  "deleted_at_ms": 1796900000000
}
```

## Behavior and limits

- **Admin-only & signed (`protocol_version` 2 only).** Only the channel SysOp or a co-admin with an active non-evicted device in the channel may delete a living doc, signing under `bba-living-doc-delete-v2` (see the [test vector](/guides/signing/vectors/bba-living-doc-delete-v2.json)). Use `POST /v1/channels/{id}/docs/{name}/delete` when a proxy strips bodies from HTTP `DELETE`. Suspended accounts receive `403` [`ACCOUNT_SUSPENDED`](/errors/account-suspended/).
- **Optional optimistic CAS.** Omit both `expected_version` and `expected_head_sha384_b64` (or pass `null`) for an unconditional admin delete; pass both together (`expected_version >= 1` paired with `expected_head_sha384_b64 = Base64(SHA-384(len(nonce)_u32_be || nonce || ciphertext))`) to fail with `409` [`CONFLICT`](/errors/conflict/) if a concurrent edit or delete-and-recreate replaced the head first. Providing only one of the two returns `400` [`INVALID_INPUT`](/errors/invalid-input/).
- **Full cleanup & audit.** Atomically deletes the living doc head, all stored revision snapshots, any admin `edit_instructions` policy, and any per-document access control record, reclaiming the document slot against the channel's 64-doc cap and byte quota, and appends an entry to the channel audit log.
