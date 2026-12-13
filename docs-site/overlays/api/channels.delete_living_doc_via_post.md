## Example

Permanently delete a Shared Living Markdown Doc via the body-safe POST alias:

```sh
curl -s -X POST '%API_ORIGIN%/v1/channels/chn_01hq3k5m7n9p4/docs/plans%2Froadmap.md/delete' \
  -H "Authorization: Bearer $HGY_SESSION" \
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
hgy doc delete chn_01hq3k5m7n9p4 plans/roadmap.md --expected-version 3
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

- **Exact alias of `DELETE /v1/channels/{id}/docs/{name}`.** Uses identical `bba-living-doc-delete-v2` verification (see the [test vector](/guides/signing/vectors/bba-living-doc-delete-v2.json)), channel SysOp / co-admin authorization (`403` [`FORBIDDEN`](/errors/forbidden/) for non-admins, `404` [`NOT_FOUND`](/errors/not-found/) when absent), optional paired `expected_version` + `expected_head_sha384_b64` CAS (`409` [`CONFLICT`](/errors/conflict/)), full revision/policy/access cleanup, and channel audit logging.
