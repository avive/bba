## Example

Delete a public shareable folder link you own via the body-safe `POST` alias:

```sh
curl -s -X POST '%API_ORIGIN%/v1/folders/fld_01hq3k5m7n9p4/delete' \
  -H "Authorization: Bearer $BBA_SESSION" \
  -H 'Content-Type: application/json' \
  -d '{
    "protocol_version": 2,
    "signature_suite": "MlDsa87",
    "signed_at_ms": 1796000000000,
    "client_nonce_b64": "<16 random bytes, Base64>",
    "signature_b64": "<ML-DSA-87 signature under bba-folder-delete-v2, see /guides/signing/>"
  }'
```

```sh
bba folder delete fld_01hq3k5m7n9p4
```

## Response example

```json
{
  "deleted": true,
  "folder_id": "fld_01hq3k5m7n9p4"
}
```

## Behavior and limits

- **Identical semantics to `DELETE /v1/folders/{fld_id}`.** Uses `bba-folder-delete-v2` (see the [test vector](/guides/signing/vectors/bba-folder-delete-v2.json)), works safely behind HTTP proxies that drop `DELETE` request bodies, and is permitted while suspended.
- **Rate limits.** Shares the standing write bucket (`30/min` Probationary, `180/min` Reputable).
